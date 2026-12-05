# prompts/

Versioned prompt files (D35): data, not compiled code. A changed prompt gets a
new file (`v1.md`, ...) and before/after eval results (docs/13 §3).
Placeholders look like `{{NAME}}` and are filled by `aimem-eval`.

| File | Used by | Placeholders |
|------|---------|--------------|
| `extract/v0.md` | `aimem-eval extract` (pilot draft, not the M1 extractor) | `TRANSCRIPT` |
| `judge/recall-v0.md` | `aimem-eval extract` (fact recall of the records) | `FACTS`, `RECORDS` |
| `judge/rubric-v0.md` | `aimem-eval run` on rubric cases | `TASK`, `CRITERIA`, `OUTPUT` |
