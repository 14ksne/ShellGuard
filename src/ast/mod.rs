//! Parsing of Dockerfiles and Bash scripts with Tree-sitter (EF-03).

use tree_sitter::{Language, Parser, Tree};

/// Tree-sitter grammar used for a given file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grammar {
    Bash,
    Dockerfile,
}

impl Grammar {
    fn language(self) -> Language {
        match self {
            Grammar::Bash => tree_sitter_bash::LANGUAGE.into(),
            Grammar::Dockerfile => tree_sitter_containerfile::LANGUAGE.into(),
        }
    }
}

/// Parses `source` with the given grammar.
///
/// Returns `None` if the grammar cannot be loaded or if parsing does not
/// complete.
pub fn parse(grammar: Grammar, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&grammar.language()).ok()?;
    parser.parse(source, None)
}
