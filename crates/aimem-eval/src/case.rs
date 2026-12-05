//! Replay case format (docs/13 §1): `fixtures/eval/cases/<id>/case.json`
//! plus `transcripts/`, `repo/` (starting state) and, for test cases,
//! `checks/` (hidden success check, copied in after the agent finishes).

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

/// Stands for the hidden checks dir in a tests command.
pub const CHECKS_PLACEHOLDER: &str = "{checks}";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub version: u32,
    /// Date the labels were frozen (docs/13 §1: before any extractor exists).
    pub frozen: String,
    pub kind: Kind,
    /// Dev cases may be used for tuning; held-out cases only for gate
    /// decisions (docs/13 §1).
    pub split: Split,
    pub origin: String,
    pub transcripts: Vec<String>,
    pub important_facts: Vec<Fact>,
    pub distractors: Vec<Distractor>,
    pub followup_task: String,
    pub success_check: SuccessCheck,
    /// Directory holding case.json; set by [`load`].
    #[serde(skip)]
    pub dir: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Code,
    Rubric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Split {
    Dev,
    HeldOut,
}

impl Split {
    pub fn name(self) -> &'static str {
        match self {
            Split::Dev => "dev",
            Split::HeldOut => "held-out",
        }
    }
}

/// Which splits a command works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitFilter {
    Only(Split),
    All,
}

impl SplitFilter {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "dev" => Ok(Self::Only(Split::Dev)),
            "held-out" => Ok(Self::Only(Split::HeldOut)),
            "all" => Ok(Self::All),
            _ => Err(format!("unknown split {s:?} (dev, held-out or all)")),
        }
    }

    fn admits(self, s: Split) -> bool {
        self == Self::All || self == Self::Only(s)
    }
}

/// What `run` and `extract` use without `--split`: held-out cases run
/// only when asked for (docs/13 §1, D56).
pub const DEFAULT_RUN_SPLIT: SplitFilter = SplitFilter::Only(Split::Dev);

/// `cases` in order, `repeat` times over: round 1 of every case, then
/// round 2, and so on. A batch that stops early leaves its last round
/// partial.
pub fn rounds(cases: &[Case], repeat: u32) -> impl Iterator<Item = &Case> {
    (0..repeat).flat_map(move |_| cases)
}

/// The cases a command runs: those in `filter`, narrowed to `wanted` ids
/// when given. Naming a case outside `filter` is an error, so a held-out
/// case never runs by accident (docs/13 §1).
pub fn select(all: Vec<Case>, filter: SplitFilter, wanted: &[String]) -> Result<Vec<Case>, String> {
    for w in wanted {
        match all.iter().find(|c| &c.id == w) {
            None => return Err(format!("no case {w:?}")),
            Some(c) if !filter.admits(c.split) => {
                return Err(format!(
                    "case {w:?} is in split {}; pass --split {} or --split all",
                    c.split.name(),
                    c.split.name()
                ));
            }
            Some(_) => {}
        }
    }
    Ok(all
        .into_iter()
        .filter(|c| filter.admits(c.split) && (wanted.is_empty() || wanted.contains(&c.id)))
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub id: String,
    pub weight: Weight,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Distractor {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum SuccessCheck {
    /// Run `command` in the work dir after copying `checks/` into it.
    Tests {
        /// Run in the work dir; the argument `{checks}` is replaced by
        /// the read-only checks dir ([`CHECKS_PLACEHOLDER`]).
        command: Vec<String>,
        /// Test name prefix -> fact id, to report which facts were applied.
        fact_map: BTreeMap<String, String>,
    },
    /// A judge grades `output_file` against weighted criteria.
    Rubric {
        output_file: String,
        pass_score: f64,
        criteria: Vec<Criterion>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: String,
    pub fact: String,
    pub weight: u32,
    pub text: String,
}

#[derive(Debug)]
pub struct CaseError(pub String);

impl fmt::Display for CaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CaseError {}

/// Loads and validates `dir/case.json`.
pub fn load(dir: &Path) -> Result<Case, CaseError> {
    let path = dir.join("case.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| CaseError(format!("{}: {e}", path.display())))?;
    let mut case: Case =
        serde_json::from_str(&text).map_err(|e| CaseError(format!("{}: {e}", path.display())))?;
    case.dir = dir.to_path_buf();
    validate(&case)?;
    Ok(case)
}

fn validate(c: &Case) -> Result<(), CaseError> {
    let err = |m: String| Err(CaseError(format!("case {}: {m}", c.id)));
    let dir_name = c.dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if dir_name != c.id {
        return err(format!("id does not match directory name {dir_name:?}"));
    }
    if c.transcripts.is_empty() || c.important_facts.is_empty() {
        return err("needs transcripts and important_facts".into());
    }
    for t in &c.transcripts {
        if !c.dir.join(t).is_file() {
            return err(format!("missing transcript {t}"));
        }
    }
    if !c.dir.join("repo").is_dir() {
        return err("missing repo/".into());
    }
    let mut ids = HashSet::new();
    for id in c
        .important_facts
        .iter()
        .map(|f| &f.id)
        .chain(c.distractors.iter().map(|d| &d.id))
    {
        if !ids.insert(id.as_str()) {
            return err(format!("duplicate id {id}"));
        }
    }
    let is_fact = |id: &str| c.important_facts.iter().any(|f| f.id == id);
    match (&c.kind, &c.success_check) {
        (Kind::Code, SuccessCheck::Tests { .. }) | (Kind::Rubric, SuccessCheck::Rubric { .. }) => {}
        _ => return err("kind does not match success_check type".into()),
    }
    match &c.success_check {
        SuccessCheck::Tests { command, fact_map } => {
            if command.is_empty() {
                return err("empty check command".into());
            }
            // The checks are mounted outside the agent's work dir (D55);
            // the command finds them through this placeholder.
            if !command.iter().any(|a| a == CHECKS_PLACEHOLDER) {
                return err(format!(
                    "check command must name the checks dir as {CHECKS_PLACEHOLDER}"
                ));
            }
            if fact_map.is_empty() {
                return err("empty fact_map".into());
            }
            if !c.dir.join("checks").is_dir() {
                return err("tests check needs checks/".into());
            }
            if let Some(f) = fact_map.values().find(|f| !is_fact(f)) {
                return err(format!("fact_map names unknown fact {f}"));
            }
        }
        SuccessCheck::Rubric {
            output_file,
            pass_score,
            criteria,
        } => {
            if criteria.is_empty() || !(0.0..=1.0).contains(pass_score) {
                return err("rubric needs criteria and 0 <= pass_score <= 1".into());
            }
            // One file name in the work dir: read without following any
            // directory the agent controlled (D55).
            if !is_plain_relative(output_file) || output_file.contains('/') {
                return err(format!("output_file {output_file:?} must be a file name"));
            }
            let mut seen = HashSet::new();
            for cr in criteria {
                if !seen.insert(cr.id.as_str()) {
                    return err(format!("duplicate criterion id {}", cr.id));
                }
                if cr.weight == 0 {
                    return err(format!("criterion {} has weight 0", cr.id));
                }
            }
            if let Some(cr) = criteria.iter().find(|cr| !is_fact(&cr.fact)) {
                return err(format!(
                    "criterion {} names unknown fact {}",
                    cr.id, cr.fact
                ));
            }
        }
    }
    Ok(())
}

/// Relative, non-empty, and only normal components (no `..`, no root).
pub fn is_plain_relative(p: &str) -> bool {
    let path = Path::new(p);
    !p.is_empty()
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// Every case directory under `root` (sorted).
pub fn load_all(root: &Path) -> Result<Vec<Case>, CaseError> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .map_err(|e| CaseError(format!("{}: {e}", root.display())))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("case.json").is_file())
        .collect();
    dirs.sort();
    dirs.iter().map(|d| load(d)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/eval/cases")
    }

    #[test]
    fn all_fixture_cases_load() {
        let cases = load_all(&fixtures()).unwrap();
        assert!(cases.len() >= 3, "pilot needs 3-4 cases");
        assert!(cases.iter().any(|c| c.kind == Kind::Rubric));
    }

    /// Loads a copy of fixture `id` with one text replacement in case.json.
    fn load_edited(id: &str, from: &str, to: &str) -> Result<Case, CaseError> {
        let tmp = std::env::temp_dir().join(format!(
            "aimem-eval-case-{}-{}",
            std::process::id(),
            from.len() * 31 + to.len()
        ));
        let dir = tmp.join(id);
        let _ = std::fs::remove_dir_all(&tmp);
        crate::run::copy_dir(&fixtures().join(id), &dir).unwrap();
        let text = std::fs::read_to_string(dir.join("case.json")).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(dir.join("case.json"), text.replacen(from, to, 1)).unwrap();
        let r = load(&dir);
        std::fs::remove_dir_all(&tmp).unwrap();
        r
    }

    fn rejects(id: &str, from: &str, to: &str, msg: &str) {
        let e = load_edited(id, from, to).unwrap_err();
        assert!(e.0.contains(msg), "{e}");
    }

    #[test]
    fn rejects_bad_cases() {
        rejects(
            "metric-glossary",
            "\"test_f5\": \"F5\"",
            "\"test_f5\": \"F9\"",
            "unknown fact F9",
        );
        rejects(
            "metric-glossary",
            "\"kind\": \"code\"",
            "\"kind\": \"rubric\"",
            "kind does not match",
        );
        rejects(
            "portfolio-selected-works",
            "\"BRIEF.md\"",
            "\"../BRIEF.md\"",
            "must be a file name",
        );
        rejects(
            "portfolio-selected-works",
            "\"BRIEF.md\"",
            "\"/tmp/BRIEF.md\"",
            "must be a file name",
        );
        rejects(
            "portfolio-selected-works",
            "\"BRIEF.md\"",
            "\"docs/BRIEF.md\"",
            "must be a file name",
        );
        rejects("metric-glossary", "\"{checks}\"", "\"checks\"", "{checks}");
        rejects(
            "portfolio-selected-works",
            "\"weight\": 1,",
            "\"weight\": 0,",
            "weight 0",
        );
        rejects(
            "metric-glossary",
            "\"split\": \"dev\"",
            "\"split\": \"test\"",
            "unknown variant",
        );
        rejects(
            "portfolio-selected-works",
            "\"id\": \"R2\"",
            "\"id\": \"R1\"",
            "duplicate criterion id R1",
        );
    }

    #[test]
    fn select_keeps_held_out_cases_out_unless_asked() {
        // Two cases with controlled splits, independent of the fixture set.
        let all = load_all(&fixtures()).unwrap();
        let mut dev = all[0].clone();
        let mut held = all[1].clone();
        dev.split = Split::Dev;
        held.split = Split::HeldOut;
        let (d, h) = (dev.id.clone(), held.id.clone());
        let two = vec![dev, held];
        let ids = |v: Vec<Case>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
        let pick = |f, w: &[String]| select(two.clone(), f, w);

        assert_eq!(
            ids(pick(SplitFilter::Only(Split::Dev), &[]).unwrap()),
            [d.as_str()]
        );
        assert_eq!(
            ids(pick(SplitFilter::Only(Split::HeldOut), &[]).unwrap()),
            [h.as_str()]
        );
        assert_eq!(
            ids(pick(SplitFilter::All, &[]).unwrap()),
            [d.clone(), h.clone()]
        );
        let e = pick(SplitFilter::Only(Split::Dev), std::slice::from_ref(&h)).unwrap_err();
        assert!(e.contains("--split held-out"), "{e}");
        let e = pick(SplitFilter::Only(Split::HeldOut), std::slice::from_ref(&d)).unwrap_err();
        assert!(e.contains("--split dev"), "{e}");
        assert_eq!(
            ids(pick(SplitFilter::All, std::slice::from_ref(&h)).unwrap()),
            [h]
        );
        assert!(pick(SplitFilter::All, &["nope".into()]).is_err());
        assert!(SplitFilter::parse("heldout").is_err());
        assert_eq!(DEFAULT_RUN_SPLIT, SplitFilter::Only(Split::Dev));
    }

    #[test]
    fn rounds_repeat_the_whole_batch_in_order() {
        let all = load_all(&fixtures()).unwrap();
        let two = &all[..2];
        let order: Vec<&str> = rounds(two, 3).map(|c| c.id.as_str()).collect();
        let (a, b) = (two[0].id.as_str(), two[1].id.as_str());
        assert_eq!(order, [a, b, a, b, a, b]);
        assert_eq!(rounds(two, 0).count(), 0);
    }
}
