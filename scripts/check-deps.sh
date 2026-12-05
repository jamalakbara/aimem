#!/usr/bin/env bash
# Enforces the dependency rules in docs/17 §3 and AGENTS.md #2.
# Looks at normal (non-dev) dependencies, transitively, via `cargo tree`.
set -euo pipefail

fail=0

deps_of() {
  cargo tree --quiet --locked -p "$1" -e normal --prefix none -f '{p}' \
    | awk '{print $1}' | sort -u | grep -vx "$1" || true
}

# forbid <crate> <reason> <pattern...>  (patterns are exact crate names)
forbid() {
  local crate=$1 reason=$2; shift 2
  local deps; deps=$(deps_of "$crate")
  for bad in "$@"; do
    if grep -qx "$bad" <<<"$deps"; then
      echo "::error::$crate must not depend on $bad ($reason)"
      fail=1
    fi
  done
}

# only_internal <crate> <allowed internal crates...>
only_internal() {
  local crate=$1; shift
  local allowed=" $* "
  while read -r dep; do
    [[ -z $dep ]] && continue
    if [[ $dep == aimem* && $allowed != *" $dep "* ]]; then
      echo "::error::$crate must not depend on internal crate $dep (docs/17 §3)"
      fail=1
    fi
  done <<<"$(deps_of "$crate")"
}

# Hook: synchronous, no network, no core (AGENTS.md #2, docs/17 §3).
forbid aimem-hook "hook is sync and offline" \
  tokio async-std smol reqwest hyper ureq isahc surf curl attohttpc
only_internal aimem-hook aimem-schema

# Schema has no internal dependencies; adapters only know the schema.
only_internal aimem-schema
only_internal aimem-adapters aimem-schema

if [[ $fail -ne 0 ]]; then
  exit 1
fi
echo "dependency rules: ok"
