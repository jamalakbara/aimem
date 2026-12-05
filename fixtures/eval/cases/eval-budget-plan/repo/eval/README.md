# Evaluation

Replay set: one directory per case (not part of this snapshot); the ids are
listed in `cases.txt`. Each case has a transcript, frozen labels, a follow-up
task and a success check (tests or a rubric graded by a judge model).

## Conditions
- `off`: the agent runs the follow-up task without memory.
- `memory`: records extracted from the case transcript are injected at
  session start.

## Commands
    python3 -m driftmoss_eval run --agent a|b --condition off|memory [--case ID] [--repeat N]
    python3 -m driftmoss_eval extract --provider x --model MODEL [--case ID]
    python3 -m driftmoss_eval judge --provider x --model MODEL --run-dir DIR

`run` starts the coding agent (API key or subscription, see `--auth`).
`extract` and `judge` call provider X and cost money.

## Metrics
- Extraction: recall of labelled facts, noise (distractors captured), cost.
- End to end: follow-up task pass rate per condition.

Every paid command appends a row to `costs.csv` (`scripts/cost_summary.py`
prints totals).
