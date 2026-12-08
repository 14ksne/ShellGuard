//! Findings shared between the detection engine and the reporters
//! (EF-07, EF-08, EF-10).
//!
//! `rules` produces a list of [`Finding`]s, `report` only reads them.
//! This module depends on neither, so reporters never duplicate rule logic.
//! A [`ScanResult`] bundles the findings with the [`AnalysisLimit`]s and the
//! partial files, so reports never present a partial analysis as complete.

use std::path::PathBuf;

use serde::Serialize;

/// How serious the detected problem is.
///
/// Variants are declared from lowest to highest so that comparisons such as
/// `severity >= Severity::High` work as expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Severity {
    Low,
    Medium,
    High,
}

/// How sure the analyzer is about a finding (EF-08).
///
/// Variants are declared from lowest to highest so that comparisons such as
/// `confidence >= Confidence::Medium` work as expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    /// Returns the confidence one level lower, with `Low` as the floor.
    ///
    /// Applied when an analysis limit makes a finding less certain
    /// (EF-08, `docs/decisions.md` §2). Limits that set confidence directly
    /// to `Low` (`source`, `trap`, `${!x}`) do not use this helper.
    pub fn lowered(self) -> Self {
        match self {
            Confidence::High => Confidence::Medium,
            Confidence::Medium | Confidence::Low => Confidence::Low,
        }
    }
}

/// Where a finding was detected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    /// Path of the analyzed file.
    pub path: PathBuf,
    /// 1-based line number, as shown in editors and SARIF.
    pub line: usize,
}

/// A single security issue detected by a rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// Identifier of the rule that fired (e.g. `X-001`).
    pub rule_id: String,
    pub severity: Severity,
    pub confidence: Confidence,
    /// Human-readable explanation of the issue.
    pub message: String,
    pub location: Location,
}

/// Kind of analysis limit (`docs/decisions.md` §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LimitKind {
    /// Syntax that could not be fully parsed or is not supported
    /// (e.g. Tree-sitter `ERROR` or `MISSING` nodes, zsh shebang).
    Syntax,
    /// Path that could not be followed (e.g. symlink, `COPY` source
    /// outside the build context).
    Path,
    /// Data flow that could not be tracked with certainty.
    Flow,
}

/// Something ShellGuard could not analyze with certainty.
///
/// Limits are reported next to findings so that a partial analysis is never
/// presented as a complete one (EF-08).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnalysisLimit {
    pub kind: LimitKind,
    pub location: Location,
    /// Human-readable explanation of what could not be analyzed.
    pub message: String,
}

/// Everything a scan produced: what reporters render.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ScanResult {
    pub findings: Vec<Finding>,
    pub limits: Vec<AnalysisLimit>,
    /// Number of files analyzed, partial ones included ("N analysés").
    pub analyzed_files: usize,
    /// Files whose syntax tree contains errors: rules ran only on their
    /// valid parts ("M partiels").
    pub partial_files: Vec<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(line: usize) -> Location {
        Location {
            path: PathBuf::from("entrypoint.sh"),
            line,
        }
    }

    #[test]
    fn lowered_confidence_drops_one_level() {
        assert_eq!(Confidence::High.lowered(), Confidence::Medium);
        assert_eq!(Confidence::Medium.lowered(), Confidence::Low);
    }

    #[test]
    fn lowered_confidence_has_low_as_floor() {
        assert_eq!(Confidence::Low.lowered(), Confidence::Low);
        assert_eq!(
            Confidence::High.lowered().lowered().lowered(),
            Confidence::Low
        );
    }

    #[test]
    fn limit_kinds_serialize_as_uppercase() {
        assert_eq!(
            serde_json::to_string(&LimitKind::Syntax).unwrap(),
            "\"SYNTAX\""
        );
        assert_eq!(serde_json::to_string(&LimitKind::Path).unwrap(), "\"PATH\"");
        assert_eq!(serde_json::to_string(&LimitKind::Flow).unwrap(), "\"FLOW\"");
    }

    #[test]
    fn analysis_limit_serializes_kind_location_and_message() {
        let limit = AnalysisLimit {
            kind: LimitKind::Syntax,
            location: location(2),
            message: "syntax error".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&limit).unwrap(),
            serde_json::json!({
                "kind": "SYNTAX",
                "location": { "path": "entrypoint.sh", "line": 2 },
                "message": "syntax error",
            })
        );
    }

    #[test]
    fn default_scan_result_is_empty() {
        let result = ScanResult::default();
        assert!(result.findings.is_empty());
        assert!(result.limits.is_empty());
        assert_eq!(result.analyzed_files, 0);
        assert!(result.partial_files.is_empty());
    }

    #[test]
    fn scan_result_lists_partial_files_separately_from_limits() {
        // A syntax limit does not always mean a partial file (e.g. a zsh
        // shebang in a `.sh` file), so partial files are listed explicitly.
        let result = ScanResult {
            findings: Vec::new(),
            limits: vec![
                AnalysisLimit {
                    kind: LimitKind::Syntax,
                    location: location(1),
                    message: "zsh shebang".to_string(),
                },
                AnalysisLimit {
                    kind: LimitKind::Syntax,
                    location: Location {
                        path: PathBuf::from("Dockerfile"),
                        line: 3,
                    },
                    message: "syntax error".to_string(),
                },
            ],
            analyzed_files: 2,
            partial_files: vec![PathBuf::from("Dockerfile")],
        };
        assert_eq!(result.partial_files, [PathBuf::from("Dockerfile")]);
        assert_eq!(result.limits.len(), 2);
    }

    #[test]
    fn levels_are_ordered_from_low_to_high() {
        assert!(Confidence::High > Confidence::Medium);
        assert!(Confidence::Medium > Confidence::Low);
        assert!(Severity::High > Severity::Medium);
        assert!(Severity::Medium > Severity::Low);
    }

    #[test]
    fn levels_serialize_as_uppercase() {
        assert_eq!(
            serde_json::to_string(&Confidence::Medium).unwrap(),
            "\"MEDIUM\""
        );
        assert_eq!(serde_json::to_string(&Severity::High).unwrap(), "\"HIGH\"");
    }
}
