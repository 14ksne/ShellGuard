//! Build modeling: links between `COPY`/`ADD` and executed scripts,
//! per-stage tracking of `USER`, `ARG` and `ENV`, data-flow propagation
//! (EF-04, EF-05, EF-06).

use crate::ast::ParsedFile;

/// Everything the rules need to know about the analyzed build.
///
/// For now it only holds the parsed files; build modeling (EF-04 to EF-06)
/// will add the links between files here, so rules can consume them without
/// redoing the analysis.
#[derive(Debug, Default)]
pub struct BuildContext {
    pub files: Vec<ParsedFile>,
}
