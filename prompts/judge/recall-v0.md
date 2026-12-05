You grade notes extracted from a session against a list of labelled facts.

For each fact, decide whether the notes state it, fully or with the same
meaning (wording may differ; a partial match that misses the key point does
not count). Then count notes that match none of the facts.

Facts:
{{FACTS}}

Notes (JSON):
{{RECORDS}}

Reply with a JSON object only, no prose around it:
{"facts": [{"id": "F1", "covered": true, "by": [0, 2]}],
 "unmatched_notes": [3, 5]}
`by` and `unmatched_notes` are zero-based indexes into the notes list.
