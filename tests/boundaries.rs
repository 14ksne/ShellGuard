//! Module boundaries: a rule produces findings, reporters and the CI policy
//! consume them without knowing which rule emitted them.

use std::path::PathBuf;

use shellguard::context::BuildContext;
use shellguard::finding::{
    AnalysisLimit, Confidence, Finding, LimitKind, Location, ScanResult, Severity,
};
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
    fn render(&self, result: &ScanResult) -> String {
        result
            .findings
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
    let result = ScanResult {
        findings: findings_for(Severity::High, Confidence::High),
        ..ScanResult::default()
    };
    assert_eq!(FakeReporter.render(&result), "T-001:1");
    // The findings were only borrowed: they are still usable.
    assert_eq!(result.findings.len(), 1);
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

/// Test reporter that prints only the scan summary.
struct SummaryReporter;

impl Reporter for SummaryReporter {
    fn render(&self, result: &ScanResult) -> String {
        format!(
            "{} analysés, {} partiels, {} limites",
            result.analyzed_files,
            result.partial_files.len(),
            result.limits.len()
        )
    }
}

#[test]
fn reporters_see_limits_and_partial_files() {
    let result = ScanResult {
        findings: Vec::new(),
        limits: vec![AnalysisLimit {
            kind: LimitKind::Syntax,
            location: Location {
                path: PathBuf::from("entrypoint.sh"),
                line: 2,
            },
            message: "syntax error".to_string(),
        }],
        analyzed_files: 3,
        partial_files: vec![PathBuf::from("entrypoint.sh")],
    };
    assert_eq!(
        SummaryReporter.render(&result),
        "3 analysés, 1 partiels, 1 limites"
    );
}
