//! Findings shared between the detection engine and the reporters
//! (EF-07, EF-08, EF-10).
//!
//! `rules` produces a list of [`Finding`]s, `report` only reads them.
//! This module depends on neither, so reporters never duplicate rule logic.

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

#[cfg(test)]
mod tests {
    use super::*;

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
