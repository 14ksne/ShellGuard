//! Rule fixtures (EF-07): every rule has a vulnerable and a safe case under
//! `tests/fixtures/`, with a parseable header and no syntax error.
//!
//! Fixtures are only read as text, never executed (EF-02).
//! The header format is documented in `tests/fixtures/README.md`.

use std::fs;
use std::path::{Path, PathBuf};

use shellguard::ast::{Grammar, parse};
use tree_sitter::Node;

/// The 14 rules of the catalog in `CLAUDE.md`.
const RULES: [&str; 14] = [
    "B-001", "B-002", "B-003", "B-004", "B-005", "B-006", "D-001", "D-002", "X-001", "X-002",
    "X-003", "X-004", "X-005", "X-006",
];

const HEADER_PREFIX: &str = "# shellguard-fixture: ";

/// Expected result of a fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    Fire,
    Clean,
}

/// Top folders and the result their fixtures must declare.
const KINDS: [(&str, Expect); 2] = [("vulnerable", Expect::Fire), ("safe", Expect::Clean)];

/// One rule folder, e.g. `vulnerable/X-004/`.
struct Fixture {
    rule: &'static str,
    expect: Expect,
    files: Vec<PathBuf>,
}

/// Header on line 1 of a fixture file.
#[derive(Debug, PartialEq, Eq)]
struct Header {
    rule: String,
    expect: Expect,
    also: Vec<String>,
}

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_else(|| panic!("{} has no UTF-8 file name", path.display()))
}

/// Sorted entries of `dir`. Symbolic links are rejected, never followed.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()))
        .map(|entry| entry.expect("directory entry").path())
        .collect();
    paths.sort();
    for path in &paths {
        let metadata = fs::symlink_metadata(path).expect("metadata");
        assert!(
            !metadata.file_type().is_symlink(),
            "{} is a symbolic link",
            path.display()
        );
    }
    paths
}

/// Lists every rule folder, after checking the layout.
fn fixtures() -> Vec<Fixture> {
    let root = fixtures_root();
    let top_entries = entries(&root);
    let top: Vec<&str> = top_entries.iter().map(|p| file_name(p)).collect();
    assert_eq!(
        top,
        ["README.md", "safe", "vulnerable"],
        "tests/fixtures/ layout"
    );

    let mut found = Vec::new();
    for (kind, expect) in KINDS {
        let folders = entries(&root.join(kind));
        let names: Vec<&str> = folders.iter().map(|p| file_name(p)).collect();
        assert_eq!(
            names, RULES,
            "{kind}/ must hold exactly one folder per rule"
        );
        for (folder, rule) in folders.iter().zip(RULES) {
            assert!(folder.is_dir(), "{} is not a folder", folder.display());
            let files = entries(folder);
            assert!(!files.is_empty(), "{} is empty", folder.display());
            for file in &files {
                assert!(file.is_file(), "{} is not a file", file.display());
            }
            found.push(Fixture {
                rule,
                expect,
                files,
            });
        }
    }
    found
}

/// Grammar matching a fixture file name (`docs/decisions.md` §3).
fn grammar_for(path: &Path) -> Option<Grammar> {
    let name = file_name(path);
    if name.starts_with("Dockerfile") {
        Some(Grammar::Dockerfile)
    } else if name.ends_with(".sh") || name.ends_with(".bash") {
        Some(Grammar::Bash)
    } else {
        None
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// 1-based line of the first `ERROR` or `MISSING` node, in document order.
fn first_error_line(root: Node<'_>) -> Option<usize> {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.is_error() || node.is_missing() {
            return Some(node.start_position().row + 1);
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    None
}

fn parse_header(line: &str) -> Result<Header, String> {
    let rest = line
        .strip_prefix(HEADER_PREFIX)
        .ok_or_else(|| format!("line 1 must start with `{HEADER_PREFIX}`"))?;
    let mut fields = rest.split(' ');
    let rule = fields
        .next()
        .and_then(|field| field.strip_prefix("rule="))
        .filter(|rule| !rule.is_empty())
        .ok_or("first field must be `rule=<RULE-ID>`")?;
    let expect = match fields
        .next()
        .and_then(|field| field.strip_prefix("expect="))
    {
        Some("fire") => Expect::Fire,
        Some("clean") => Expect::Clean,
        _ => return Err("second field must be `expect=fire` or `expect=clean`".to_string()),
    };
    let also = match fields.next() {
        None => Vec::new(),
        Some(field) => field
            .strip_prefix("also=")
            .ok_or("third field must be `also=<RULE-ID>[,<RULE-ID>...]`")?
            .split(',')
            .map(str::to_string)
            .collect(),
    };
    if fields.next().is_some() {
        return Err("unexpected field after `also=`".to_string());
    }
    Ok(Header {
        rule: rule.to_string(),
        expect,
        also,
    })
}

#[test]
fn every_rule_has_a_vulnerable_and_a_safe_fixture() {
    let fixtures = fixtures();
    assert_eq!(fixtures.len(), RULES.len() * KINDS.len());
}

#[test]
fn fixtures_parse_without_syntax_errors() {
    let mut failures = Vec::new();
    for fixture in fixtures() {
        for path in &fixture.files {
            let Some(grammar) = grammar_for(path) else {
                failures.push(format!(
                    "{}: not a Dockerfile* or .sh/.bash file",
                    path.display()
                ));
                continue;
            };
            let source = read(path);
            let Some(tree) = parse(grammar, &source) else {
                failures.push(format!("{}: parsing did not complete", path.display()));
                continue;
            };
            if let Some(line) = first_error_line(tree.root_node()) {
                failures.push(format!("{}:{line}: syntax error", path.display()));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "fixtures with errors:\n{}",
        failures.join("\n")
    );
}

#[test]
fn fixture_headers_match_their_folder() {
    let mut failures = Vec::new();
    for fixture in fixtures() {
        let mut first_header: Option<String> = None;
        for path in &fixture.files {
            let source = read(path);
            let line = source.lines().next().unwrap_or_default();
            let header = match parse_header(line) {
                Ok(header) => header,
                Err(error) => {
                    failures.push(format!("{}: {error}", path.display()));
                    continue;
                }
            };
            if header.rule != fixture.rule {
                failures.push(format!("{}: rule must be {}", path.display(), fixture.rule));
            }
            if header.expect != fixture.expect {
                failures.push(format!(
                    "{}: expect must be {:?}",
                    path.display(),
                    fixture.expect
                ));
            }
            for (index, other) in header.also.iter().enumerate() {
                if !RULES.contains(&other.as_str()) || other == fixture.rule {
                    failures.push(format!("{}: invalid also rule {other}", path.display()));
                }
                if header.also[..index].contains(other) {
                    failures.push(format!("{}: duplicate also rule {other}", path.display()));
                }
            }
            match &first_header {
                None => first_header = Some(line.to_string()),
                Some(first) if first != line => failures.push(format!(
                    "{}: header differs from the other files of the folder",
                    path.display()
                )),
                Some(_) => {}
            }
        }
    }
    assert!(
        failures.is_empty(),
        "invalid headers:\n{}",
        failures.join("\n")
    );
}

#[test]
fn header_format_is_strict() {
    assert_eq!(
        parse_header("# shellguard-fixture: rule=X-004 expect=fire also=B-002,B-001"),
        Ok(Header {
            rule: "X-004".to_string(),
            expect: Expect::Fire,
            also: vec!["B-002".to_string(), "B-001".to_string()],
        })
    );
    assert_eq!(
        parse_header("# shellguard-fixture: rule=B-001 expect=clean"),
        Ok(Header {
            rule: "B-001".to_string(),
            expect: Expect::Clean,
            also: Vec::new(),
        })
    );
    for invalid in [
        "#!/bin/bash",
        "# shellguard-fixture: rule= expect=fire",
        "# shellguard-fixture: expect=fire rule=B-001",
        "# shellguard-fixture: rule=B-001 expect=maybe",
        "# shellguard-fixture: rule=B-001  expect=fire",
        "# shellguard-fixture: rule=B-001 expect=fire B-002",
        "# shellguard-fixture: rule=B-001 expect=fire also=B-002 extra",
    ] {
        assert!(parse_header(invalid).is_err(), "accepted: {invalid}");
    }
}

#[cfg(unix)]
#[test]
fn fixtures_are_not_executable() {
    use std::os::unix::fs::PermissionsExt;

    for fixture in fixtures() {
        for path in &fixture.files {
            let mode = fs::metadata(path).expect("metadata").permissions().mode();
            assert_eq!(mode & 0o111, 0, "{} is executable", path.display());
        }
    }
}
