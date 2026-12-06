#!/usr/bin/env bash
# Local quality gate for the areas a branch changed, compared with origin/development.
# tf finish runs it before it opens a PR. CI runs the full gate on every push.
# Usage: scripts/verify.sh [--all]
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
cd "$root"
export PATH="$HOME/.config/.foundry/bin:$HOME/.foundry/bin:$HOME/.elan/bin:$HOME/.cargo/bin:$PATH"

if [[ "${1:-}" == "--all" ]]; then
  changed=$'agent/\ncontracts/\nproofs/\nprompts/\nconfig/\nscripts/'
else
  git fetch -q origin development || true
  changed="$(git diff --name-only origin/development...HEAD; git diff --name-only HEAD)"
fi
# Checks if the changed files start with the specified string.
# $1: The prefix string to search.
# Returns: 0 if the prefix exists, 1 otherwise.
has() { grep -qE "^$1" <<<"$changed"; }

if has 'agent/'; then
  echo "== rust"
  (cd agent && cargo fmt --all --check \
    && cargo clippy --workspace --all-targets --locked -- -D warnings \
    && RUSTDOCFLAGS="-D warnings -D missing_docs" cargo doc --workspace --no-deps --locked -q \
    && cargo test --workspace --lib --locked \
    && cargo deny check -s)
fi

if has 'contracts/'; then
  echo "== solidity"
  (cd contracts && forge fmt --check && forge build --sizes \
    && forge test --no-match-path 'test/fork/**' \
    && npx --yes solhint@6 --quiet 'src/**/*.sol')
fi

if has 'proofs/'; then
  echo "== lean"
  (cd proofs && lake build)
  bash scripts/check_proofs.sh proofs
  if has 'proofs/checker/'; then
    (cd proofs/checker && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
  fi
fi

if has 'scripts/'; then
  echo "== scripts"
  shell_files=(scripts/ops.sh scripts/verify.sh scripts/check_proofs.sh scripts/tests/ops_test.sh scripts/tests/deploy_test.sh scripts/tests/images_test.sh scripts/tests/prompts_test.sh scripts/tests/check_proofs_test.sh)
  bash -n "${shell_files[@]}"
  if command -v shellcheck >/dev/null 2>&1; then shellcheck "${shell_files[@]}"; fi
  bash scripts/tests/ops_test.sh
  bash scripts/tests/check_proofs_test.sh
fi

if has 'deploy/' || has '\.dockerignore' || has 'proofs/checker/Dockerfile' || has 'proofs/\.dockerignore' || has '\.github/workflows/images\.yml' || has 'scripts/'; then
  echo "== deploy"
  bash scripts/tests/deploy_test.sh
  bash scripts/tests/images_test.sh
fi

if has 'prompts/' || has 'config/' || has 'scripts/'; then
  echo "== prompts and config"
  bash scripts/tests/prompts_test.sh
  for f in $(git ls-files 'prompts/**/*.json' 'config/*.json'); do python3 -m json.tool "$f" >/dev/null; done
  if grep -E '"(set_bands|sign_quote|redeem|mint_at_value|post_hcs|heartbeat|pull_buy_side)"' prompts/tools/scopes.json; then
    echo "locked tool in prompts/tools/scopes.json" >&2
    exit 1
  fi
fi

echo "verify: ok"
