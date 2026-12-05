//! Pilot extraction (docs/15 pilot): one extractor call per case with the
//! draft prompt, then a recall judgement against the labelled facts. Only
//! for measuring cost per session and a first recall number; the M1
//! extractor lives in aimem-core.

use crate::case::Case;
use crate::checks::first_json_object;
use crate::exec::Exec;
use crate::judge::{fill, judge};
use crate::render::{events, transcript_text};
use aimem_providers::{ChatProvider, ChatRequest, Message, Role, Usage};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

pub struct Prices {
    /// USD per million input tokens.
    pub input: f64,
    pub output: f64,
    pub cached_input: Option<f64>,
}

pub struct ExtractOptions<'a> {
    pub extract_template: &'a str,
    pub recall_template: &'a str,
    pub judge_model: &'a str,
    pub prices: Prices,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtractReport {
    pub case_id: String,
    pub model: String,
    pub transcript_chars: usize,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub notes: usize,
    pub facts_covered: Vec<String>,
    pub facts_missed: Vec<String>,
    /// Recall over facts weighted high only, and over all facts.
    pub recall_high: Option<f64>,
    pub recall_all: Option<f64>,
    pub unmatched_notes: Option<usize>,
    pub judge_cost_usd: Option<f64>,
    pub error: Option<String>,
}

pub fn extract_case(
    provider: &dyn ChatProvider,
    exec: &dyn Exec,
    case: &Case,
    opts: &ExtractOptions<'_>,
    out_dir: &Path,
) -> ExtractReport {
    let mut rep = ExtractReport {
        case_id: case.id.clone(),
        model: String::new(),
        transcript_chars: 0,
        input_tokens: 0,
        cached_input_tokens: 0,
        output_tokens: 0,
        cost_usd: 0.0,
        notes: 0,
        facts_covered: vec![],
        facts_missed: vec![],
        recall_high: None,
        recall_all: None,
        unmatched_notes: None,
        judge_cost_usd: None,
        error: None,
    };
    if let Err(e) = inner(provider, exec, case, opts, out_dir, &mut rep) {
        rep.error = Some(e);
    }
    rep
}

fn inner(
    provider: &dyn ChatProvider,
    exec: &dyn Exec,
    case: &Case,
    opts: &ExtractOptions<'_>,
    out_dir: &Path,
    rep: &mut ExtractReport,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let text = transcript_text(&events(case).map_err(|e| format!("read transcript: {e}"))?);
    rep.transcript_chars = text.chars().count();
    let prompt = fill(opts.extract_template, &[("TRANSCRIPT", &text)])?;
    let completion = provider
        .chat(&ChatRequest {
            messages: vec![Message {
                role: Role::User,
                content: prompt,
            }],
            json: true,
            max_output_tokens: 4000,
            temperature: 0.0,
        })
        .map_err(|e| e.to_string())?;
    rep.model = completion.model.clone();
    record_usage(rep, &completion.usage, &opts.prices);
    let _ = std::fs::write(out_dir.join("records.json"), &completion.text);
    let records = first_json_object(&completion.text)
        .and_then(|v| v.get("records").cloned())
        .and_then(|r| r.as_array().cloned())
        .ok_or("extractor reply has no records array")?;
    rep.notes = records.len();

    let facts: String = case
        .important_facts
        .iter()
        .map(|f| format!("- {}: {}\n", f.id, f.text))
        .collect();
    let notes = serde_json::to_string_pretty(&Value::Array(records)).map_err(|e| e.to_string())?;
    let prompt = fill(
        opts.recall_template,
        &[("FACTS", &facts), ("RECORDS", &notes)],
    )?;
    let judge_dir = out_dir.join("judge");
    std::fs::create_dir_all(&judge_dir).map_err(|e| e.to_string())?;
    let j = judge(exec, &prompt, opts.judge_model, &judge_dir)?;
    let _ = std::fs::write(out_dir.join("recall.json"), j.value.to_string());
    rep.judge_cost_usd = j.usage.cost_usd;
    apply_recall(rep, case, &j.value);
    Ok(())
}

fn record_usage(rep: &mut ExtractReport, u: &Usage, p: &Prices) {
    rep.input_tokens = u.input_tokens;
    rep.cached_input_tokens = u.cached_input_tokens;
    rep.output_tokens = u.output_tokens;
    rep.cost_usd = u.cost_usd(p.input, p.output, p.cached_input);
}

/// Recall from a judge reply `{"facts": [{"id", "covered"}], "unmatched_notes": [...]}`.
/// Facts the judge left out count as missed.
fn apply_recall(rep: &mut ExtractReport, case: &Case, v: &Value) {
    let covered: Vec<String> = v["facts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["covered"].as_bool() == Some(true))
        .filter_map(|f| f["id"].as_str().map(str::to_owned))
        .collect();
    let recall = |pred: &dyn Fn(&crate::case::Fact) -> bool| {
        let pool: Vec<_> = case.important_facts.iter().filter(|f| pred(f)).collect();
        (!pool.is_empty()).then(|| {
            pool.iter().filter(|f| covered.contains(&f.id)).count() as f64 / pool.len() as f64
        })
    };
    rep.recall_high = recall(&|f| f.weight == crate::case::Weight::High);
    rep.recall_all = recall(&|_| true);
    rep.facts_covered = case
        .important_facts
        .iter()
        .filter(|f| covered.contains(&f.id))
        .map(|f| f.id.clone())
        .collect();
    rep.facts_missed = case
        .important_facts
        .iter()
        .filter(|f| !covered.contains(&f.id))
        .map(|f| f.id.clone())
        .collect();
    rep.unmatched_notes = v["unmatched_notes"].as_array().map(Vec::len);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::load;
    use crate::exec::{ProcOutput, ProcSpec};
    use aimem_providers::{Completion, ProviderError};
    use std::cell::RefCell;
    use std::io;

    struct FakeLlm {
        seen: RefCell<String>,
    }

    impl ChatProvider for FakeLlm {
        fn chat(&self, req: &ChatRequest) -> Result<Completion, ProviderError> {
            *self.seen.borrow_mut() = req.messages[0].content.clone();
            Ok(Completion {
                text: r#"{"records": [{"title": "a"}, {"title": "b"}, {"title": "c"}]}"#.into(),
                model: "fake-mini".into(),
                usage: Usage {
                    input_tokens: 2_000_000,
                    cached_input_tokens: 0,
                    output_tokens: 1_000_000,
                },
            })
        }
    }

    struct FakeJudge;

    impl Exec for FakeJudge {
        fn run(&self, _: &ProcSpec) -> io::Result<ProcOutput> {
            let result = r#"{"facts": [{"id": "F1", "covered": true}, {"id": "F2", "covered": true},
                {"id": "F4", "covered": true}], "unmatched_notes": [2]}"#;
            Ok(ProcOutput {
                code: Some(0),
                stdout: serde_json::json!({"type": "result", "is_error": false,
                    "total_cost_usd": 0.02, "result": result, "usage": {}})
                .to_string(),
                ..Default::default()
            })
        }
    }

    #[test]
    fn cost_and_recall() {
        let case = load(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/eval/cases/metric-glossary"),
        )
        .unwrap();
        let llm = FakeLlm {
            seen: RefCell::new(String::new()),
        };
        let dir = std::env::temp_dir().join(format!("aimem-eval-extract-{}", std::process::id()));
        let opts = ExtractOptions {
            extract_template: "T:\n{{TRANSCRIPT}}",
            recall_template: "{{FACTS}}\n{{RECORDS}}",
            judge_model: "j",
            prices: Prices {
                input: 0.15,
                output: 0.60,
                cached_input: None,
            },
        };
        let rep = extract_case(&llm, &FakeJudge, &case, &opts, &dir);
        assert_eq!(rep.error, None);
        assert!(llm.seen.borrow().contains("[user] Produk minta tooltip"));
        assert!((rep.cost_usd - 0.90).abs() < 1e-9);
        assert_eq!(rep.notes, 3);
        assert_eq!(rep.facts_covered, ["F1", "F2", "F4"]);
        assert_eq!(rep.facts_missed, ["F3", "F5", "F6"]);
        assert!((rep.recall_high.unwrap() - 2.0 / 3.0).abs() < 1e-9);
        assert!((rep.recall_all.unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(rep.unmatched_notes, Some(1));
        assert_eq!(rep.judge_cost_usd, Some(0.02));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
