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
  if grep -rnE '\b(sorry|admit|axiom|native_decide)\b' proofs/Merc; then
    echo "forbidden token in proofs/Merc" >&2
    exit 1
  fi
  if has 'proofs/checker/'; then
    (cd proofs/checker && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
  fi
fi

if has 'scripts/'; then
  echo "== scripts"
  bash -n scripts/ops.sh scripts/verify.sh scripts/tests/ops_test.sh
  if command -v shellcheck >/dev/null 2>&1; then shellcheck scripts/ops.sh scripts/verify.sh scripts/tests/ops_test.sh; fi
  bash scripts/tests/ops_test.sh
fi

if has 'prompts/' || has 'config/'; then
  echo "== prompts and config"
  for f in $(git ls-files 'prompts/**/*.json' 'config/*.json'); do python3 -m json.tool "$f" >/dev/null; done
  if grep -E '"(set_bands|sign_quote|redeem|mint_at_value|post_hcs|heartbeat|pull_buy_side)"' prompts/tools/scopes.json; then
    echo "locked tool in prompts/tools/scopes.json" >&2
    exit 1
  fi
fi

echo "verify: ok"
