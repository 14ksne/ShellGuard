//! Preliminary syntax tests: the Tree-sitter grammars load and produce
//! an error-free AST on simple inputs.

use std::path::PathBuf;

use shellguard::ast::{BashParser, DockerfileParser, Grammar, Parser, parse};
use shellguard::finding::LimitKind;

#[test]
fn parses_bash_script() {
    let tree = parse(Grammar::Bash, "#!/bin/bash\necho \"$HOME\"\n").expect("Bash AST");
    assert_eq!(tree.root_node().kind(), "program");
    assert!(!tree.root_node().has_error());
}

#[test]
fn parses_dockerfile() {
    let source = "FROM alpine:3.20\nCOPY entrypoint.sh /app/\nUSER app\nENTRYPOINT [\"/app/entrypoint.sh\"]\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    assert_eq!(tree.root_node().kind(), "source_file");
    assert!(!tree.root_node().has_error());
}

#[test]
fn reports_bash_syntax_error() {
    let tree = parse(Grammar::Bash, "if then fi (\n").expect("Bash AST");
    assert!(tree.root_node().has_error());
}

#[test]
fn parsers_are_usable_as_trait_objects() {
    let parsers: [(&dyn Parser, &str); 2] = [
        (&BashParser, "echo ok\nif then fi (\n"),
        (&DockerfileParser, "FROM alpine\nENV\n"),
    ];
    for (parser, source) in parsers {
        let file = parser
            .parse_file(PathBuf::from("input"), source.to_string())
            .expect("parsed file");
        assert_eq!(file.grammar, parser.grammar());
        assert!(file.is_partial());
        let limit = file.syntax_limit().expect("syntax limit");
        assert_eq!(limit.kind, LimitKind::Syntax);
        assert_eq!(limit.location.line, 2);
    }
}
