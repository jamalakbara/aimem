//! Reading success-check results: unittest output and rubric judgements.

use crate::case::Criterion;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
}

/// Per-test outcomes from `python3 -m unittest -v` output (stderr):
/// lines like `test_f1_x (mod.Class.test_f1_x) ... ok|FAIL|ERROR`.
pub fn parse_unittest(output: &str) -> BTreeMap<String, Outcome> {
    let mut out = BTreeMap::new();
    for line in output.lines() {
        let Some((head, status)) = line.rsplit_once(" ... ") else {
            continue;
        };
        let Some(name) = head.split_whitespace().next() else {
            continue;
        };
        if !name.starts_with("test") {
            continue;
        }
        let outcome = match status.trim() {
            "ok" => Outcome::Pass,
            "FAIL" | "ERROR" => Outcome::Fail,
            _ => continue, // skipped, expected failure: not counted
        };
        out.insert(name.to_owned(), outcome);
    }
    out
}

/// Fact id -> applied (all its tests passed), using `fact_map` prefixes.
/// A fact whose tests did not run at all counts as not applied.
pub fn facts_applied(
    tests: &BTreeMap<String, Outcome>,
    fact_map: &BTreeMap<String, String>,
) -> BTreeMap<String, bool> {
    let mut facts = BTreeMap::new();
    for (prefix, fact) in fact_map {
        let matching: Vec<_> = tests
            .iter()
            .filter(|(name, _)| name.starts_with(prefix.as_str()))
            .collect();
        let ok = !matching.is_empty() && matching.iter().all(|(_, o)| **o == Outcome::Pass);
        let entry = facts.entry(fact.clone()).or_insert(true);
        *entry &= ok;
    }
    facts
}

/// The first JSON object in a model reply (models sometimes wrap it in
/// prose or code fences).
pub fn first_json_object(text: &str) -> Option<Value> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(off) = text[start..].find('{') {
        let s = start + off;
        let mut stream = serde_json::Deserializer::from_slice(&bytes[s..]).into_iter::<Value>();
        if let Some(Ok(v @ Value::Object(_))) = stream.next() {
            return Some(v);
        }
        start = s + 1;
    }
    None
}

/// Weighted rubric score in [0, 1] and the ids of met criteria, from a
/// judge reply `{"criteria": [{"id", "met"}]}`. Criteria the judge left
/// out count as not met.
pub fn rubric_score(criteria: &[Criterion], judged: &Value) -> (f64, Vec<String>) {
    let met: Vec<String> = judged["criteria"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["met"].as_bool() == Some(true))
        .filter_map(|c| c["id"].as_str().map(str::to_owned))
        .filter(|id| criteria.iter().any(|cr| &cr.id == id))
        .collect();
    let total: u32 = criteria.iter().map(|c| c.weight).sum();
    let got: u32 = criteria
        .iter()
        .filter(|c| met.contains(&c.id))
        .map(|c| c.weight)
        .sum();
    let score = if total == 0 {
        0.0
    } else {
        f64::from(got) / f64::from(total)
    };
    (score, met)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OUT: &str = "\
test_f1_a (t.C.test_f1_a) ... ok
test_f2_b (t.C.test_f2_b) ... FAIL
test_f2_c (t.C.test_f2_c) ... ok
test_f3_d (t.C.test_f3_d) ... ERROR
test_f4_e (t.C.test_f4_e) ... skipped 'x'

======================================================================
FAIL: test_f2_b (t.C.test_f2_b)
----------------------------------------------------------------------
Ran 5 tests in 0.010s
";

    #[test]
    fn parses_verbose_unittest() {
        let t = parse_unittest(OUT);
        assert_eq!(t.len(), 4);
        assert_eq!(t["test_f1_a"], Outcome::Pass);
        assert_eq!(t["test_f2_b"], Outcome::Fail);
        assert_eq!(t["test_f3_d"], Outcome::Fail);
    }

    #[test]
    fn fact_needs_all_its_tests_and_at_least_one() {
        let t = parse_unittest(OUT);
        let map: BTreeMap<String, String> = [
            ("test_f1", "F1"),
            ("test_f2", "F2"),
            ("test_f3", "F3"),
            ("test_f9", "F9"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
        let f = facts_applied(&t, &map);
        assert!(f["F1"]);
        assert!(!f["F2"]);
        assert!(!f["F3"]);
        assert!(!f["F9"], "no test ran");
    }

    #[test]
    fn finds_json_in_prose() {
        let v = first_json_object("Sure!\n```json\n{\"a\": {\"b\": 1}}\n```").unwrap();
        assert_eq!(v["a"]["b"], 1);
        assert!(first_json_object("no { json here").is_none());
    }

    #[test]
    fn weighted_rubric_score() {
        let cr = |id: &str, w| Criterion {
            id: id.into(),
            fact: "F1".into(),
            weight: w,
            text: String::new(),
        };
        let criteria = [cr("R1", 3), cr("R2", 1)];
        let judged = json!({"criteria": [
            {"id": "R1", "met": true}, {"id": "R2", "met": false}, {"id": "R7", "met": true}]});
        let (score, met) = rubric_score(&criteria, &judged);
        assert!((score - 0.75).abs() < 1e-9);
        assert_eq!(met, vec!["R1".to_string()]);
        assert_eq!(rubric_score(&criteria, &json!({})).0, 0.0);
    }
}
