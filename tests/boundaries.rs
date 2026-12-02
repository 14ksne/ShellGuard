//! Module boundaries: a rule produces findings, reporters and the CI policy
//! consume them without knowing which rule emitted them.

use std::path::PathBuf;

use shellguard::context::BuildContext;
use shellguard::finding::{Confidence, Finding, Location, Severity};
use shellguard::report::{CiPolicy, Reporter};
use shellguard::rules::{Rule, run};

/// Test rule that always reports one issue with the given levels.
struct FakeRule {
    severity: Severity,
    confidence: Confidence,
}

impl Rule for FakeRule {
    fn id(&self) -> &'static str {
        "T-001"
    }

    fn check(&self, _context: &BuildContext) -> Vec<Finding> {
        vec![Finding {
            rule_id: self.id().to_string(),
            severity: self.severity,
            confidence: self.confidence,
            message: "test finding".to_string(),
            location: Location {
                path: PathBuf::from("Dockerfile"),
                line: 1,
            },
        }]
    }
}

/// Test reporter that prints one `rule_id:line` per finding.
struct FakeReporter;

impl Reporter for FakeReporter {
    fn render(&self, findings: &[Finding]) -> String {
        findings
            .iter()
            .map(|f| format!("{}:{}", f.rule_id, f.location.line))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn findings_for(severity: Severity, confidence: Confidence) -> Vec<Finding> {
    let rule = FakeRule {
        severity,
        confidence,
    };
    run(&[&rule], &BuildContext::default())
}

#[test]
fn reporters_share_the_same_findings() {
    let findings = findings_for(Severity::High, Confidence::High);
    assert_eq!(FakeReporter.render(&findings), "T-001:1");
    // The findings were only borrowed: they are still usable.
    assert_eq!(findings.len(), 1);
}

#[test]
fn ci_fails_on_high_severity_with_enough_confidence() {
    let policy = CiPolicy::default();
    assert!(policy.fails(&findings_for(Severity::High, Confidence::Medium)));
    assert!(policy.fails(&findings_for(Severity::High, Confidence::High)));
}

#[test]
fn ci_passes_on_low_confidence_or_lower_severity() {
    let policy = CiPolicy::default();
    assert!(!policy.fails(&findings_for(Severity::High, Confidence::Low)));
    assert!(!policy.fails(&findings_for(Severity::Medium, Confidence::High)));
    assert!(!policy.fails(&[]));
}
