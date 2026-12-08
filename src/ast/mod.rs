//! Parsing of Dockerfiles and Bash scripts with Tree-sitter (EF-03).
//!
//! A tree with `ERROR` or `MISSING` nodes is not a parse failure: the file is
//! partial, rules run on its valid parts and a [`LimitKind::Syntax`] limit is
//! recorded (`docs/decisions.md` §3). Only a grammar that cannot be loaded or
//! a parse that does not complete is a [`ParseError`].

use std::fmt;
use std::path::PathBuf;

use tree_sitter::{Language, Node, Parser as TsParser, Tree};

use crate::finding::{AnalysisLimit, LimitKind, Location};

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

    fn name(self) -> &'static str {
        match self {
            Grammar::Bash => "Bash",
            Grammar::Dockerfile => "Dockerfile",
        }
    }
}

/// Why parsing failed, without the file path (added by [`Parser::parse_file`]).
enum Failure {
    GrammarLoad(String),
    Incomplete,
}

fn try_parse(grammar: Grammar, source: &str) -> Result<Tree, Failure> {
    let mut parser = TsParser::new();
    parser
        .set_language(&grammar.language())
        .map_err(|error| Failure::GrammarLoad(error.to_string()))?;
    parser.parse(source, None).ok_or(Failure::Incomplete)
}

/// Parses `source` with the given grammar.
///
/// Returns `None` if the grammar cannot be loaded or if parsing does not
/// complete. Use a [`Parser`] to know which of the two happened.
pub fn parse(grammar: Grammar, source: &str) -> Option<Tree> {
    try_parse(grammar, source).ok()
}

/// Error returned when a file cannot be parsed at all.
///
/// Syntax errors in the file are not reported here: see
/// [`ParsedFile::is_partial`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The Tree-sitter grammar could not be loaded (e.g. ABI mismatch).
    GrammarLoad {
        path: PathBuf,
        grammar: Grammar,
        reason: String,
    },
    /// Tree-sitter did not complete the parse.
    Incomplete { path: PathBuf, grammar: Grammar },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::GrammarLoad {
                path,
                grammar,
                reason,
            } => write!(
                f,
                "cannot load the {} grammar to parse {}: {reason}",
                grammar.name(),
                path.display()
            ),
            ParseError::Incomplete { path, grammar } => write!(
                f,
                "the {} parser did not complete on {}",
                grammar.name(),
                path.display()
            ),
        }
    }
}

impl std::error::Error for ParseError {}

/// Turns the source of one file type into a [`ParsedFile`] (EF-03).
pub trait Parser {
    /// Grammar used by this parser.
    fn grammar(&self) -> Grammar;

    /// Parses `source` and bundles it with its path.
    ///
    /// A file with syntax errors is still returned: check
    /// [`ParsedFile::is_partial`] and [`ParsedFile::syntax_limit`].
    fn parse_file(&self, path: PathBuf, source: String) -> Result<ParsedFile, ParseError> {
        let grammar = self.grammar();
        match try_parse(grammar, &source) {
            Ok(tree) => Ok(ParsedFile {
                path,
                grammar,
                source,
                tree,
            }),
            Err(Failure::GrammarLoad(reason)) => Err(ParseError::GrammarLoad {
                path,
                grammar,
                reason,
            }),
            Err(Failure::Incomplete) => Err(ParseError::Incomplete { path, grammar }),
        }
    }
}

/// Parser for Bash scripts (`tree-sitter-bash`).
#[derive(Debug, Default, Clone, Copy)]
pub struct BashParser;

impl Parser for BashParser {
    fn grammar(&self) -> Grammar {
        Grammar::Bash
    }
}

/// Parser for Dockerfiles (`tree-sitter-containerfile`).
#[derive(Debug, Default, Clone, Copy)]
pub struct DockerfileParser;

impl Parser for DockerfileParser {
    fn grammar(&self) -> Grammar {
        Grammar::Dockerfile
    }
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

    /// Returns `true` if the tree contains an `ERROR` or `MISSING` node:
    /// rules can only analyze the valid parts of the file.
    pub fn is_partial(&self) -> bool {
        self.tree.root_node().has_error()
    }

    /// Returns the syntax limit of a partial file, located at the first
    /// syntax error, or `None` if the file has no syntax error.
    ///
    /// Returns `Some` whenever [`ParsedFile::is_partial`] is `true`, even when
    /// the error is in a hidden grammar node that no tree walk can see.
    pub fn syntax_limit(&self) -> Option<AnalysisLimit> {
        let (line, message) = match first_syntax_error(self.tree.root_node())? {
            ErrorSite::Visible(node) => {
                let message = if node.is_missing() {
                    format!(
                        "syntax error: missing `{}`; only the valid parts of this file were analyzed",
                        node.kind()
                    )
                } else {
                    "syntax error; only the valid parts of this file were analyzed".to_string()
                };
                (node.start_position().row + 1, message)
            }
            ErrorSite::Hidden(node) => (
                last_non_blank_line(node, &self.source),
                "syntax error: incomplete construct; only the valid parts of this file were analyzed"
                    .to_string(),
            ),
        };
        // A node can start or end after the last newline: keep the location
        // on a line that exists.
        let last_line = self.source.lines().count().max(1);
        let line = line.min(last_line);
        Some(AnalysisLimit {
            kind: LimitKind::Syntax,
            location: Location {
                path: self.path.clone(),
                line,
            },
            message,
        })
    }
}

/// Where the first syntax error of a tree is.
enum ErrorSite<'tree> {
    /// An `ERROR` node, a `MISSING` node or a stray token: the error starts
    /// where this node starts.
    Visible(Node<'tree>),
    /// The error is in a hidden grammar node below this one (e.g. a token
    /// missing after a final `\` continuation): it is located at the last
    /// non-blank character of this node.
    Hidden(Node<'tree>),
}

/// 1-based line of the last non-blank character of `node`.
///
/// A node can take in the newlines and blank lines that follow its last
/// token: they are ignored. A blank node, or a byte range that does not fit
/// `source`, falls back to the line where the node starts.
fn last_non_blank_line(node: Node<'_>, source: &str) -> usize {
    let start_line = node.start_position().row + 1;
    match source.get(node.byte_range()).map(str::trim_end) {
        Some(text) if !text.is_empty() => start_line + text.matches('\n').count(),
        _ => start_line,
    }
}

/// Finds the first syntax error, in document order.
///
/// Tree-sitter often starts an `ERROR` node at the last valid statement
/// before the error, so inside an `ERROR` node the first stray token
/// (anonymous child) is a better location than the node itself.
/// The search follows one branch down the tree, without recursion, so deep
/// inputs cannot overflow the stack. It returns `Some` whenever the root
/// has an error.
fn first_syntax_error(root: Node<'_>) -> Option<ErrorSite<'_>> {
    if !root.has_error() {
        return None;
    }
    let mut node = root;
    loop {
        if node.is_missing() {
            return Some(ErrorSite::Visible(node));
        }
        let in_error = node.is_error();
        let mut cursor = node.walk();
        let next = node.children(&mut cursor).find(|child| {
            child.has_error() || child.is_missing() || (in_error && !child.is_named())
        });
        match next {
            // A stray token inside an `ERROR` node: the error starts here.
            Some(child) if in_error && !child.has_error() && !child.is_missing() => {
                return Some(ErrorSite::Visible(child));
            }
            Some(child) => node = child,
            // An `ERROR` node with no stray token: the error starts here.
            None if in_error => return Some(ErrorSite::Visible(node)),
            // No visible child holds the error: it is in a hidden node.
            None => return Some(ErrorSite::Hidden(node)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lists `(kind, 1-based line)` of every ERROR and MISSING node, to check
    /// that a test input really produces the tree it is meant to test.
    fn error_nodes(file: &ParsedFile) -> Vec<(&'static str, usize)> {
        let mut found = Vec::new();
        let mut stack = vec![file.tree.root_node()];
        while let Some(node) = stack.pop() {
            if node.is_error() {
                found.push(("ERROR", node.start_position().row + 1));
            } else if node.is_missing() {
                found.push(("MISSING", node.start_position().row + 1));
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        found
    }

    fn bash(source: &str) -> ParsedFile {
        BashParser
            .parse_file(PathBuf::from("entrypoint.sh"), source.to_string())
            .unwrap()
    }

    fn dockerfile(source: &str) -> ParsedFile {
        DockerfileParser
            .parse_file(PathBuf::from("Dockerfile"), source.to_string())
            .unwrap()
    }

    #[test]
    fn parsers_use_their_grammar() {
        assert_eq!(BashParser.grammar(), Grammar::Bash);
        assert_eq!(DockerfileParser.grammar(), Grammar::Dockerfile);
    }

    #[test]
    fn valid_bash_is_complete() {
        let file = bash("#!/bin/bash\necho \"$HOME\"\n");
        assert_eq!(file.path, PathBuf::from("entrypoint.sh"));
        assert_eq!(file.grammar, Grammar::Bash);
        assert_eq!(file.tree.root_node().kind(), "program");
        assert!(!file.is_partial());
        assert_eq!(file.syntax_limit(), None);
    }

    #[test]
    fn valid_dockerfile_is_complete() {
        let file = dockerfile("FROM alpine:3.20\nUSER app\n");
        assert_eq!(file.grammar, Grammar::Dockerfile);
        assert_eq!(file.tree.root_node().kind(), "source_file");
        assert!(!file.is_partial());
        assert_eq!(file.syntax_limit(), None);
    }

    #[test]
    fn error_node_marks_bash_partial_at_the_error_line() {
        let file = bash("echo ok\nif then fi (\n");
        // Tree-sitter starts the ERROR node at line 1 (the valid `echo ok`),
        // but the error itself is on line 2.
        assert_eq!(error_nodes(&file), [("ERROR", 1)]);
        assert!(file.is_partial());
        assert_eq!(
            file.syntax_limit(),
            Some(AnalysisLimit {
                kind: LimitKind::Syntax,
                location: Location {
                    path: PathBuf::from("entrypoint.sh"),
                    line: 2,
                },
                message: "syntax error; only the valid parts of this file were analyzed"
                    .to_string(),
            })
        );
    }

    #[test]
    fn missing_node_marks_bash_partial() {
        let file = bash("echo ok\nif true; then\n  echo hi\n");
        // The missing `fi` is placed after the last newline (line 4): the
        // limit stays on the last line of the file.
        assert_eq!(error_nodes(&file), [("MISSING", 4)]);
        assert!(file.is_partial());
        let limit = file.syntax_limit().unwrap();
        assert_eq!(limit.kind, LimitKind::Syntax);
        assert_eq!(limit.location.line, 3);
        assert!(limit.message.contains("missing `fi`"));
    }

    #[test]
    fn missing_node_inside_a_line_keeps_its_line() {
        let file = bash("x=$(echo hi\necho done");
        assert!(
            error_nodes(&file)
                .iter()
                .any(|&(kind, _)| kind == "MISSING")
        );
        let limit = file.syntax_limit().unwrap();
        assert_eq!(limit.location.line, 2);
        assert!(limit.message.contains("missing `)`"));
    }

    #[test]
    fn error_node_marks_dockerfile_partial_at_the_error_line() {
        let file = dockerfile("FROM alpine\nRUN echo ok\nENV\nUSER app\n");
        assert_eq!(error_nodes(&file), [("ERROR", 3)]);
        assert!(file.is_partial());
        let limit = file.syntax_limit().unwrap();
        assert_eq!(limit.kind, LimitKind::Syntax);
        assert_eq!(limit.location.path, PathBuf::from("Dockerfile"));
        assert_eq!(limit.location.line, 3);
    }

    #[test]
    fn limit_points_to_the_first_of_several_errors() {
        let file = bash("echo ok\nif then fi (\necho a\necho b\nfoo() { ) }\n");
        // Two ERROR nodes, and stray tokens up to line 5.
        assert_eq!(error_nodes(&file), [("ERROR", 1), ("ERROR", 2)]);
        assert_eq!(file.syntax_limit().unwrap().location.line, 2);
    }

    #[test]
    fn parsed_file_new_and_parse_file_agree() {
        let source = "echo ok\nif then fi (\n";
        let old =
            ParsedFile::new(PathBuf::from("a.sh"), Grammar::Bash, source.to_string()).unwrap();
        let new = bash(source);
        assert_eq!(
            old.tree.root_node().to_sexp(),
            new.tree.root_node().to_sexp()
        );
        assert_eq!(old.syntax_limit().map(|l| l.location.line), Some(2));
    }

    #[test]
    fn parse_errors_explain_what_failed() {
        let grammar_load = ParseError::GrammarLoad {
            path: PathBuf::from("Dockerfile"),
            grammar: Grammar::Dockerfile,
            reason: "incompatible ABI".to_string(),
        };
        assert_eq!(
            grammar_load.to_string(),
            "cannot load the Dockerfile grammar to parse Dockerfile: incompatible ABI"
        );
        let incomplete = ParseError::Incomplete {
            path: PathBuf::from("entrypoint.sh"),
            grammar: Grammar::Bash,
        };
        assert_eq!(
            incomplete.to_string(),
            "the Bash parser did not complete on entrypoint.sh"
        );
    }

    const HIDDEN_ERROR_MESSAGE: &str =
        "syntax error: incomplete construct; only the valid parts of this file were analyzed";

    #[test]
    fn hidden_missing_token_marks_dockerfile_partial() {
        let file = dockerfile("FROM alpine\nRUN echo a \\\n");
        // The token missing after the final `\` is in a hidden grammar node:
        // no tree walk sees an ERROR or MISSING node, but the root has an error.
        assert_eq!(error_nodes(&file), []);
        assert!(file.tree.root_node().has_error());
        assert!(file.is_partial());
        let limit = file.syntax_limit().unwrap();
        assert_eq!(limit.kind, LimitKind::Syntax);
        assert_eq!(limit.location.line, 2);
        assert_eq!(limit.message, HIDDEN_ERROR_MESSAGE);
    }

    #[test]
    fn hidden_error_points_at_the_last_line_of_the_continuation() {
        let file = dockerfile("FROM alpine\nRUN echo a \\\n    b \\\n");
        assert_eq!(error_nodes(&file), []);
        // The RUN starts on line 2; the continuation is left open on line 3.
        let limit = file.syntax_limit().unwrap();
        assert_eq!(limit.location.line, 3);
        assert_eq!(limit.message, HIDDEN_ERROR_MESSAGE);
    }

    #[test]
    fn hidden_error_ignores_trailing_blank_lines() {
        let file = dockerfile("FROM alpine\nRUN echo a \\\n    b \\\n\n");
        assert_eq!(error_nodes(&file), []);
        // The node takes in the blank line 4; the open `\` is on line 3.
        let limit = file.syntax_limit().unwrap();
        assert_eq!(limit.location.line, 3);
        assert_eq!(limit.message, HIDDEN_ERROR_MESSAGE);
    }

    #[test]
    fn final_backslash_without_newline_is_accepted_by_the_grammar() {
        // tree-sitter-containerfile parses a final `\` with no newline after
        // it as a complete RUN: there is no syntax error, so the file is not
        // partial. ShellGuard adds no text-based detection on top of the tree.
        let file = dockerfile("FROM alpine\nRUN echo a \\");
        assert!(!file.tree.root_node().has_error());
        assert!(!file.is_partial());
        assert_eq!(file.syntax_limit(), None);
    }

    /// Every input used by the parsing tests (this module and
    /// `tests/parsing.rs`), plus edge cases around errors and continuations.
    const SAMPLES: &[(Grammar, &str)] = &[
        (Grammar::Bash, "#!/bin/bash\necho \"$HOME\"\n"),
        (Grammar::Bash, "if then fi (\n"),
        (Grammar::Bash, "echo ok\nif then fi (\n"),
        (Grammar::Bash, "echo ok\nif true; then\n  echo hi\n"),
        (Grammar::Bash, "x=$(echo hi\necho done"),
        (
            Grammar::Bash,
            "echo ok\nif then fi (\necho a\necho b\nfoo() { ) }\n",
        ),
        (Grammar::Bash, "echo a \\"),
        (Grammar::Bash, "echo a \\\n"),
        (Grammar::Bash, ""),
        (Grammar::Dockerfile, "FROM alpine:3.20\nUSER app\n"),
        (
            Grammar::Dockerfile,
            "FROM alpine:3.20\nCOPY entrypoint.sh /app/\nUSER app\nENTRYPOINT [\"/app/entrypoint.sh\"]\n",
        ),
        (
            Grammar::Dockerfile,
            "FROM alpine\nRUN echo ok\nENV\nUSER app\n",
        ),
        (Grammar::Dockerfile, "FROM alpine\nENV\n"),
        (Grammar::Dockerfile, "FROM alpine\nENV A=1 \\"),
        (Grammar::Dockerfile, "FROM alpine\nRUN echo a \\"),
        (Grammar::Dockerfile, "FROM alpine\nRUN echo a \\\n"),
        (
            Grammar::Dockerfile,
            "FROM alpine\nRUN echo a \\\n    b \\\n",
        ),
        (
            Grammar::Dockerfile,
            "FROM alpine\nRUN echo a \\\n    b \\\n\n",
        ),
        (
            Grammar::Dockerfile,
            "FROM alpine\nRUN echo a \\\n    b \\\nUSER app\n",
        ),
        (Grammar::Dockerfile, ""),
    ];

    #[test]
    fn partial_files_always_have_a_syntax_limit_on_a_real_line() {
        let mut partial = 0;
        for &(grammar, source) in SAMPLES {
            let file = match grammar {
                Grammar::Bash => bash(source),
                Grammar::Dockerfile => dockerfile(source),
            };
            let limit = file.syntax_limit();
            assert_eq!(file.is_partial(), limit.is_some(), "{grammar:?} {source:?}");
            if let Some(limit) = limit {
                partial += 1;
                let last_line = source.lines().count().max(1);
                assert!(
                    (1..=last_line).contains(&limit.location.line),
                    "{grammar:?} {source:?}: line {} outside 1..={last_line}",
                    limit.location.line
                );
            }
        }
        // The list must cover both cases, or the invariant proves nothing.
        assert!(partial > 0 && partial < SAMPLES.len());
    }
}
