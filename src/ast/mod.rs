//! Parsing of Dockerfiles and Bash scripts with Tree-sitter (EF-03).

use std::path::PathBuf;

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

/// A file together with its source text and syntax tree.
///
/// The source is kept because Tree-sitter nodes only store byte ranges:
/// rules need it to read the text of a node.
#[derive(Debug)]
pub struct ParsedFile {
    pub path: PathBuf,
    pub grammar: Grammar,
    pub source: String,
    pub tree: Tree,
}

impl ParsedFile {
    /// Parses `source` and bundles it with its path.
    ///
    /// Returns `None` under the same conditions as [`parse`].
    pub fn new(path: PathBuf, grammar: Grammar, source: String) -> Option<Self> {
        let tree = parse(grammar, &source)?;
        Some(Self {
            path,
            grammar,
            source,
            tree,
        })
    }
}
