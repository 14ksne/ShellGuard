//! Preliminary syntax tests: the Tree-sitter grammars load and produce
//! an error-free AST on simple inputs.

use shellguard::ast::{Grammar, parse};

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
