#!/usr/bin/env bash
# Enforces the dependency rules in docs/17 §3 and AGENTS.md #2.
# Looks at normal (non-dev) dependencies, transitively, for all targets
# (so a platform-specific dependency cannot slip past a Linux-only run).
# Any failure of `cargo tree` itself fails the check.
set -euo pipefail

fail=0
DEPS=""

# Sets DEPS to the transitive normal dependencies of $1 (excluding itself).
load_deps() {
  local tree
  if ! tree=$(cargo tree --quiet --locked --target all -p "$1" -e normal --prefix none -f '{p}'); then
    echo "::error::cargo tree failed for $1"
    exit 2
  fi
  DEPS=$(awk -v self="$1" '$1 != self {print $1}' <<<"$tree" | sort -u)
}

# forbid <crate> <reason> <crate names...>
forbid() {
  local crate=$1 reason=$2; shift 2
  load_deps "$crate"
  local bad
  for bad in "$@"; do
    if grep -qx -- "$bad" <<<"$DEPS"; then
      echo "::error::$crate must not depend on $bad ($reason)"
      fail=1
    fi
  done
}

# only_internal <crate> <allowed internal crates...>
only_internal() {
  local crate=$1; shift
  local allowed=" $* " dep
  load_deps "$crate"
  while read -r dep; do
    [[ -z $dep ]] && continue
    if [[ $dep == aimem* && $allowed != *" $dep "* ]]; then
      echo "::error::$crate must not depend on internal crate $dep (docs/17 §3)"
      fail=1
    fi
  done <<<"$DEPS"
}

HTTP_AND_ASYNC=(tokio async-std smol reqwest hyper ureq isahc surf curl attohttpc)

# Hook: synchronous, no network, no core (AGENTS.md #2, docs/17 §3).
forbid aimem-hook "hook is sync and offline" "${HTTP_AND_ASYNC[@]}"
only_internal aimem-hook aimem-schema aimem-adapters aimem-redact

# Schema has no internal dependencies; adapters only know the schema.
only_internal aimem-schema
only_internal aimem-adapters aimem-schema

# Core depends on schema and on traits, not on concrete implementations:
# no assembling crates, and no storage/network implementation crates.
only_internal aimem-core aimem-schema aimem-store aimem-providers aimem-redact
forbid aimem-core "core uses traits, not concrete implementations" \
  rusqlite sqlx postgres tokio-postgres "${HTTP_AND_ASYNC[@]}"

if [[ $fail -ne 0 ]]; then
  exit 1
fi
echo "dependency rules: ok"
