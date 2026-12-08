//! Heredoc and line-continuation tests for the Bash and Dockerfile grammars
//! (EF-03).
//!
//! These tests pin the current behavior of `ast::parse` on these inputs. They
//! do not mean that ShellGuard supports heredocs: Dockerfile heredocs remain
//! a known limit (`docs/specs/ShellGuard_CdC.md` §1, `docs/decisions.md` §1
//! and §3). A heredoc that parses without error is still not analyzed.
//! If a grammar update changes one of these behaviors, the test should fail
//! so that the change is noticed and reviewed.

use shellguard::ast::{Grammar, parse};
use tree_sitter::{Node, Tree};

/// Returns every node of `tree` in pre-order, including anonymous and
/// `MISSING` nodes.
fn all_nodes(tree: &Tree) -> Vec<Node<'_>> {
    let mut nodes = Vec::new();
    let mut cursor = tree.walk();
    loop {
        nodes.push(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return nodes;
            }
        }
    }
}

// --- Bash ---------------------------------------------------------------

#[test]
fn bash_unquoted_heredoc_parses_without_error_and_exposes_expansion() {
    let source = "cat <<EOF\nhello $USER\nEOF\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    for kind in ["heredoc_redirect", "heredoc_start", "heredoc_end"] {
        assert!(nodes.iter().any(|n| n.kind() == kind), "missing {kind}");
    }
    let expansion = nodes
        .iter()
        .find(|n| n.kind() == "simple_expansion")
        .expect("simple_expansion in body");
    assert_eq!(expansion.parent().map(|p| p.kind()), Some("heredoc_body"));
}

#[test]
fn bash_quoted_heredoc_parses_without_error_and_has_no_expansion() {
    let source = "cat <<'EOF'\nhello $USER\nEOF\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    assert!(nodes.iter().any(|n| n.kind() == "heredoc_body"));
    assert!(!nodes.iter().any(|n| n.kind() == "simple_expansion"));
}

#[test]
fn bash_dash_heredoc_with_tabs_parses_without_error() {
    let source = "if true; then\n\tcat <<-EOF\n\thello $USER\n\tEOF\nfi\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    let end = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_end")
        .expect("heredoc_end");
    assert!(!end.is_missing());
    assert!(nodes.iter().any(|n| n.kind() == "simple_expansion"));
}

#[test]
fn bash_heredoc_with_custom_delimiter_parses_without_error() {
    let source = "cat <<END_OF_CONFIG\nkey=value\nEND_OF_CONFIG\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    let end = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_end")
        .expect("heredoc_end");
    assert_eq!(&source[end.byte_range()], "END_OF_CONFIG");

    // A body without expansion has no child node: its text is only
    // reachable through the byte range of `heredoc_body`.
    let body = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_body")
        .expect("heredoc_body");
    assert_eq!(body.named_child_count(), 0);
}

#[test]
fn bash_multiline_heredoc_parses_without_error_and_keeps_next_command() {
    let source =
        "cat <<EOF > /etc/app.conf\nline one\nline two $HOME\nline three\nEOF\necho done\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    let root = tree.root_node();
    assert!(!root.has_error());

    let nodes = all_nodes(&tree);
    assert!(nodes.iter().any(|n| n.kind() == "file_redirect"));
    let end = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_end")
        .expect("heredoc_end");
    assert_eq!(end.start_position().row, 4);

    // The command after the heredoc is a separate statement on line 6.
    assert_eq!(root.named_child_count(), 2);
    let next = root.named_child(1).expect("second statement");
    assert_eq!(next.kind(), "command");
    assert_eq!(next.start_position().row, 5);
}

#[test]
fn bash_backslash_continuation_parses_without_error_as_one_statement() {
    let source = "apt-get update && \\\n    apt-get install -y \\\n    curl\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    let root = tree.root_node();
    assert!(!root.has_error());

    assert_eq!(root.named_child_count(), 1);
    let list = root.named_child(0).expect("list");
    assert_eq!(list.kind(), "list");
    assert_eq!(list.start_position().row, 0);
    assert_eq!(list.end_position().row, 2);
}

#[test]
fn bash_heredoc_missing_terminator_produces_missing_end_node() {
    let source = "cat <<EOF\nhello\nworld\n";
    let tree = parse(Grammar::Bash, source).expect("Bash AST");
    assert!(tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    let end = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_end")
        .expect("heredoc_end");
    assert!(end.is_missing());
}

// --- Dockerfile ---------------------------------------------------------

#[test]
fn dockerfile_run_heredoc_parses_without_error_with_opaque_body() {
    let source = "FROM alpine:3.20\nRUN <<EOF\napk add curl\necho $HOME\nEOF\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    assert!(nodes.iter().any(|n| n.kind() == "heredoc_marker"));
    let block = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_block")
        .expect("heredoc_block");
    assert_eq!(block.parent().map(|p| p.kind()), Some("run_instruction"));

    // The body is not parsed as shell: only content and end nodes.
    let mut cursor = block.walk();
    let children: Vec<&str> = block
        .named_children(&mut cursor)
        .map(|n| n.kind())
        .collect();
    assert_eq!(children, ["heredoc_content", "heredoc_end"]);
}

#[test]
fn dockerfile_copy_heredoc_parses_without_error_with_marker_as_path() {
    let source = "FROM alpine:3.20\nCOPY <<EOF /app/config.txt\nkey=value\nEOF\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    let marker = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_marker")
        .expect("heredoc_marker");
    assert_eq!(marker.parent().map(|p| p.kind()), Some("path"));
    let block = nodes
        .iter()
        .find(|n| n.kind() == "heredoc_block")
        .expect("heredoc_block");
    assert_eq!(block.parent().map(|p| p.kind()), Some("copy_instruction"));
}

#[test]
fn dockerfile_run_backslash_continuation_parses_without_error_as_one_instruction() {
    let source = "FROM alpine:3.20\nRUN apk update && \\\n    apk add curl && \\\n    rm -rf /var/cache/apk/*\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    let continuations = nodes
        .iter()
        .filter(|n| n.kind() == "line_continuation")
        .count();
    assert_eq!(continuations, 2);
    let run = nodes
        .iter()
        .find(|n| n.kind() == "run_instruction")
        .expect("run_instruction");
    assert_eq!(run.start_position().row, 1);
    assert_eq!(run.end_position().row, 3);
}

#[test]
fn dockerfile_comment_inside_continuation_parses_without_error() {
    let source = "FROM alpine:3.20\nRUN apk update && \\\n# install curl\n    apk add curl\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    assert!(!tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    let comment = nodes
        .iter()
        .find(|n| n.kind() == "comment")
        .expect("comment");
    assert_eq!(comment.parent().map(|p| p.kind()), Some("shell_command"));
    let run = nodes
        .iter()
        .find(|n| n.kind() == "run_instruction")
        .expect("run_instruction");
    assert_eq!(run.end_position().row, 3);
}

#[test]
fn dockerfile_unterminated_heredoc_produces_error_node() {
    let source = "FROM alpine:3.20\nRUN <<EOF\napk add curl\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    assert!(tree.root_node().has_error());

    let nodes = all_nodes(&tree);
    assert!(nodes.iter().any(|n| n.is_error()));
    assert!(nodes.iter().any(|n| n.kind() == "heredoc_marker"));
    assert!(!nodes.iter().any(|n| n.kind() == "heredoc_block"));
}

#[test]
fn dockerfile_unterminated_continuation_has_error_without_visible_error_node() {
    let source = "FROM alpine:3.20\nRUN apk update && \\\n";
    let tree = parse(Grammar::Dockerfile, source).expect("Dockerfile AST");
    let root = tree.root_node();
    assert!(root.has_error());

    // The grammar inserts a MISSING token whose symbol is hidden, so a tree
    // walk never reaches it: no visited node is ERROR or MISSING. Only
    // `has_error()` (and the S-expression) reveal the problem.
    let nodes = all_nodes(&tree);
    assert!(nodes.iter().any(|n| n.kind() == "line_continuation"));
    assert!(!nodes.iter().any(|n| n.is_error() || n.is_missing()));
    assert!(root.to_sexp().contains("MISSING"));
}
