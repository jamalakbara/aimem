# driftmoss

Local memory for coding agents (synthetic example project). A hook captures
agent sessions into a local spool; an extractor turns them into short memory
records; later sessions get the relevant records injected at start.

- `docs/roadmap.md` milestones
- `eval/` replay set and evaluation harness notes
- `driftmoss_eval/` harness entry point (stub in this snapshot)
- `scripts/cost_summary.py` sums the eval cost log

Owner decides anything that spends money. Agents propose, the owner approves.
