//! Reading success-check results: unittest output and rubric judgements.

use crate::case::Criterion;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    /// Skipped or expected failure: did not show the fact applied.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    /// Method name, matched against `fact_map` prefixes.
    pub method: String,
    pub outcome: Outcome,
}

/// Per-test outcomes from `python3 -m unittest -v` output (stderr), keyed
/// by the fully qualified test id so same-named methods in different
/// classes stay apart. Lines look like
/// `test_f1_x (mod.Class.test_f1_x) ... ok|FAIL|ERROR|skipped '..'`.
pub fn parse_unittest(output: &str) -> BTreeMap<String, TestResult> {
    let mut out = BTreeMap::new();
    for line in output.lines() {
        let Some((head, status)) = line.rsplit_once(" ... ") else {
            continue;
        };
        let mut parts = head.split_whitespace();
        let Some(method) = parts.next() else {
            continue;
        };
        if !method.starts_with("test") {
            continue;
        }
        let id = match parts
            .next()
            .and_then(|p| p.strip_prefix('(')?.strip_suffix(')'))
        {
            Some(q) if q.ends_with(method) => q.to_owned(),
            Some(q) => format!("{q}.{method}"),
            None => method.to_owned(),
        };
        let status = status.trim();
        let outcome = if status == "ok" {
            Outcome::Pass
        } else if status == "FAIL" || status == "ERROR" || status == "unexpected success" {
            Outcome::Fail
        } else if status.starts_with("skipped") || status == "expected failure" {
            Outcome::Skip
        } else {
            continue;
        };
        out.insert(
            id,
            TestResult {
                method: method.to_owned(),
                outcome,
            },
        );
    }
    out
}

/// Fact id -> applied: at least one of its tests ran and every one of them
/// passed (a skipped or missing test means not applied).
pub fn facts_applied(
    tests: &BTreeMap<String, TestResult>,
    fact_map: &BTreeMap<String, String>,
) -> BTreeMap<String, bool> {
    let mut facts = BTreeMap::new();
    for (prefix, fact) in fact_map {
        let matching: Vec<_> = tests
            .values()
            .filter(|t| t.method.starts_with(prefix.as_str()))
            .collect();
        let ok = !matching.is_empty() && matching.iter().all(|t| t.outcome == Outcome::Pass);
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
/// judge reply `{"criteria": [{"id", "met"}]}`. The reply must judge every
/// criterion with a boolean `met`; anything else is an invalid judgement,
/// not a zero score.
pub fn rubric_score(criteria: &[Criterion], judged: &Value) -> Result<(f64, Vec<String>), String> {
    let items = judged["criteria"]
        .as_array()
        .ok_or("judge reply has no criteria array")?;
    let mut met = Vec::new();
    for cr in criteria {
        let item = items
            .iter()
            .find(|i| i["id"].as_str() == Some(&cr.id))
            .ok_or_else(|| format!("judge reply leaves out criterion {}", cr.id))?;
        match item["met"].as_bool() {
            Some(true) => met.push(cr.id.clone()),
            Some(false) => {}
            None => return Err(format!("criterion {}: met is not a boolean", cr.id)),
        }
    }
    let total: u64 = criteria.iter().map(|c| u64::from(c.weight)).sum();
    let got: u64 = criteria
        .iter()
        .filter(|c| met.contains(&c.id))
        .map(|c| u64::from(c.weight))
        .sum();
    if total == 0 {
        return Err("rubric weights sum to zero".into());
    }
    Ok((got as f64 / total as f64, met))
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
test_f1_a (t.D.test_f1_a) ... FAIL
test_f5_g (t.C) ... ok

======================================================================
FAIL: test_f2_b (t.C.test_f2_b)
----------------------------------------------------------------------
Ran 5 tests in 0.010s
";

    #[test]
    fn parses_verbose_unittest() {
        let t = parse_unittest(OUT);
        assert_eq!(t.len(), 7);
        assert_eq!(t["t.C.test_f1_a"].outcome, Outcome::Pass);
        assert_eq!(t["t.C.test_f2_b"].outcome, Outcome::Fail);
        assert_eq!(t["t.C.test_f3_d"].outcome, Outcome::Fail);
        assert_eq!(t["t.C.test_f4_e"].outcome, Outcome::Skip);
        // Same method name in another class is kept apart.
        assert_eq!(t["t.D.test_f1_a"].outcome, Outcome::Fail);
    }

    #[test]
    fn fact_needs_all_its_tests_and_at_least_one() {
        let t = parse_unittest(OUT);
        let map: BTreeMap<String, String> = [
            ("test_f1", "F1"),
            ("test_f2", "F2"),
            ("test_f3", "F3"),
            ("test_f4", "F4"),
            ("test_f5", "F5"),
            ("test_f9", "F9"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
        let f = facts_applied(&t, &map);
        assert!(!f["F1"], "fails in class D");
        assert!(!f["F2"]);
        assert!(!f["F4"], "skipped is not applied");
        assert!(f["F5"], "old-style id (t.C)");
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
        let (score, met) = rubric_score(&criteria, &judged).unwrap();
        assert!((score - 0.75).abs() < 1e-9);
        assert_eq!(met, vec!["R1".to_string()]);
        assert!(rubric_score(&criteria, &json!({})).is_err());
        assert!(
            rubric_score(&criteria, &json!({"criteria": [{"id": "R1", "met": true}]})).is_err()
        );
        assert!(
            rubric_score(
                &criteria,
                &json!({"criteria": [
                {"id": "R1", "met": "yes"}, {"id": "R2", "met": false}]})
            )
            .is_err()
        );
        let big = [cr("R1", u32::MAX), cr("R2", u32::MAX)];
        let all = json!({"criteria": [{"id": "R1", "met": true}, {"id": "R2", "met": false}]});
        assert!((rubric_score(&big, &all).unwrap().0 - 0.5).abs() < 1e-9);
    }
}
