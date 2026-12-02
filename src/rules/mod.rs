//! Detection engine for the 14 security rules
//! (`X-001` to `X-006`, `B-001` to `B-006`, `D-001`, `D-002`) (EF-07).
//!
//! Rules read a [`BuildContext`] and emit [`Finding`]s. They know nothing
//! about output formats: that is the job of [`crate::report`].

use crate::context::BuildContext;
use crate::finding::Finding;

/// A security rule.
pub trait Rule {
    /// Identifier of the rule (e.g. `X-001`).
    fn id(&self) -> &'static str;

    /// Analyzes the build and returns every issue found (empty if none).
    fn check(&self, context: &BuildContext) -> Vec<Finding>;
}

/// Runs every rule on the build and collects all their findings.
pub fn run(rules: &[&dyn Rule], context: &BuildContext) -> Vec<Finding> {
    rules.iter().flat_map(|rule| rule.check(context)).collect()
}
