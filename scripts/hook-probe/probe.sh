#!/usr/bin/env bash
# Test hook used by scripts/hook-probe/run.py (docs/16 Q16). Not product code.
#
#   probe.sh <agent> <event> <mode> [arg]
#
# Appends START/END lines (epoch seconds, ms) to $PROBE_LOG/<agent>.log and
# saves its stdin to $PROBE_LOG/<agent>.<event>.<pid>.json. A hook killed by
# the agent's timeout leaves a START without an END.
#
# Modes: ok | sleep SECONDS | ctx TEXT (plain stdout) |
#        ctxjson TEXT (hookSpecificOutput.additionalContext) | fail (exit 1)
agent=$1 ev=$2 mode=${3:-ok} arg=${4:-}
log=${PROBE_LOG:?PROBE_LOG must be set}/$agent.log
now() { date +%s.%3N; }
input=$(timeout 2 cat)
printf '%s START %s mode=%s pid=%s internal=%s\n' \
  "$(now)" "$ev" "$mode" $$ "${AIMEM_INTERNAL-unset}" >> "$log"
printf '%s' "$input" > "$PROBE_LOG/$agent.$ev.$$.json"
case $mode in
  sleep) sleep "$arg" ;;
  ctx) printf '%s\n' "$arg" ;;
  ctxjson)
    printf '{"hookSpecificOutput":{"hookEventName":"%s","additionalContext":"%s"}}\n' \
      "$ev" "$arg" ;;
  fail)
    echo "probe failure" >&2
    printf '%s END %s exit=1\n' "$(now)" "$ev" >> "$log"
    exit 1 ;;
esac
printf '%s END %s\n' "$(now)" "$ev" >> "$log"
exit 0
