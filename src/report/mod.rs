//! Confidence levels, Terminal / JSON / SARIF reports and CI policy
//! (EF-08, EF-09, EF-10).
//!
//! Reporters only read [`Finding`]s: they never depend on [`crate::rules`],
//! so every format shows the same results without duplicating rule logic.

use crate::finding::{Confidence, Finding, Severity};

/// An output format (terminal, JSON, SARIF...).
pub trait Reporter {
    /// Formats the findings into the text to print or write.
    fn render(&self, findings: &[Finding]) -> String;
}

/// Decides whether the CI pipeline must fail (EF-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CiPolicy {
    /// Minimal severity that makes the pipeline fail.
    pub fail_on: Severity,
    /// Findings below this confidence are ignored.
    pub min_confidence: Confidence,
}

impl Default for CiPolicy {
    /// `fail_on = high`, `min_confidence = medium`, as required by the spec.
    fn default() -> Self {
        Self {
            fail_on: Severity::High,
            min_confidence: Confidence::Medium,
        }
    }
}

impl CiPolicy {
    /// Returns `true` if at least one finding matches the policy.
    pub fn fails(&self, findings: &[Finding]) -> bool {
        findings
            .iter()
            .any(|f| f.severity >= self.fail_on && f.confidence >= self.min_confidence)
    }
}
