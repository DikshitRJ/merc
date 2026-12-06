//! Integration tests for the prompt loader (spec: model-steps / Prompt reload).
//!
//! The tests load the repository's `prompts/` folder, copy it to a scratch folder, break a file
//! and reload, as a `SIGHUP` would.
//!
//! Imports: `merc-models` (the loader).
//! Functions: `repo_prompts_load_and_hash`, `prompt_reload_keeps_old_on_error`,
//! `render_fills_placeholders_and_appends_skills`, `loader_rejects_bad_files`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use merc_models::{ModelSlot, OutputKind, PromptError, PromptStore};

/// The repository's prompts folder.
fn repo_prompts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../prompts")
}

/// Copies a folder tree.
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A scratch copy of the prompts folder.
fn scratch() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "merc-prompts-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    copy_dir(&repo_prompts(), &dir);
    dir
}

#[test]
fn repo_prompts_load_and_hash() {
    let store = PromptStore::load(&repo_prompts()).unwrap();
    let set = store.current();
    let plan = set.step("plan").unwrap();
    assert_eq!(plan.model_slot, ModelSlot::Strong);
    assert_eq!(plan.output, OutputKind::PlanJson);
    assert_eq!(plan.skills, vec!["planner".to_owned()]);
    assert_eq!(set.step("learn").unwrap().model_slot, ModelSlot::Cheap);
    let hashes = set.hashes();
    for name in ["steps/plan.md", "skills/planner.md", "decisions/judge.json"] {
        let hash = hashes.get(name).expect(name);
        assert_eq!(hash.len(), 64, "{name}");
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
    }
    assert!(set.decision("triage").unwrap().contains("needs_decision"));
}

/// Scenario: Bad placeholder. WHEN a step file has an unknown placeholder and SIGHUP arrives
/// THEN the old prompt stays active.
#[test]
fn prompt_reload_keeps_old_on_error() {
    let dir = scratch();
    let store = PromptStore::load(&dir).unwrap();
    let before = store.current();
    let old_hash = before.hashes().get("steps/plan.md").cloned().unwrap();

    let plan = dir.join("steps/plan.md");
    let text = fs::read_to_string(&plan).unwrap();
    fs::write(
        &plan,
        format!("{text}\nExtra: {{{{no_such_placeholder}}}}\n"),
    )
    .unwrap();
    let err = store.reload().unwrap_err();
    assert!(
        matches!(err, PromptError::UnknownPlaceholder { .. }),
        "{err}"
    );

    let after = store.current();
    assert_eq!(after.hashes().get("steps/plan.md"), Some(&old_hash));
    assert!(
        !after
            .step("plan")
            .unwrap()
            .body
            .contains("no_such_placeholder")
    );

    // Fixing the file and reloading again takes the new text.
    fs::write(&plan, format!("{text}\nExtra line.\n")).unwrap();
    store.reload().unwrap();
    let fixed = store.current();
    assert_ne!(fixed.hashes().get("steps/plan.md"), Some(&old_hash));
    assert!(fixed.step("plan").unwrap().body.contains("Extra line."));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn render_fills_placeholders_and_appends_skills() {
    let store = PromptStore::load(&repo_prompts()).unwrap();
    let set = store.current();
    let mut values = BTreeMap::new();
    for key in [
        "label",
        "p_used",
        "p_star",
        "r_min",
        "horizon_hours",
        "label_policy",
        "prove_feedback",
        "plan_inputs",
    ] {
        values.insert(key.to_owned(), format!("<{key}>"));
    }
    let text = set.render("plan", &values).unwrap();
    assert!(text.contains("<label>") && text.contains("<plan_inputs>"));
    assert!(!text.contains("{{"));
    // The planner skill follows the step prompt.
    let skill = set.skill("planner").unwrap();
    assert!(text.ends_with(skill.trim_end()) || text.contains(skill.trim()));

    values.remove("label");
    let err = set.render("plan", &values).unwrap_err();
    assert!(matches!(err, PromptError::MissingValue { .. }), "{err}");
}

#[test]
fn loader_rejects_bad_files() {
    let dir = scratch();
    let step = dir.join("steps/summarize.md");
    let good = fs::read_to_string(&step).unwrap();

    fs::write(&step, good.replace("step: summarize", "step: wrong_name")).unwrap();
    assert!(matches!(
        PromptStore::load(&dir),
        Err(PromptError::Front { .. })
    ));

    fs::write(&step, good.replace("skills: []", "skills: [no_such_skill]")).unwrap();
    assert!(matches!(
        PromptStore::load(&dir),
        Err(PromptError::UnknownSkill { .. })
    ));

    fs::write(&step, good.replace("model_slot: cheap", "model_slot: huge")).unwrap();
    assert!(matches!(
        PromptStore::load(&dir),
        Err(PromptError::Front { .. })
    ));

    fs::write(&step, "no front matter here").unwrap();
    assert!(matches!(
        PromptStore::load(&dir),
        Err(PromptError::Front { .. })
    ));
    fs::remove_dir_all(dir).ok();
}
