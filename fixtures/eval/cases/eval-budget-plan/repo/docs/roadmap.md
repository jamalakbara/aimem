# Roadmap

## M0: capture and replay set
- Hook writes sessions to the local spool, never blocks the agent.
- Replay set of 16 synthetic cases (`eval/cases.txt`), labels frozen before
  the extractor exists.
- Pilot: run 4 cases end to end with agent A and agent B.

## M1: extractor and gate
- Extractor turns transcripts into memory records (provider X).
- Gate G1: memory must help on the replay set compared with no memory.
- Evaluation budget estimate: US$200–1,500 depending on scale.

## M2: retrieval tuning
- Tune ranking weights against the dev split only.
