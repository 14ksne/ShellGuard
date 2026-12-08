//! Parsing spike: measures how the Tree-sitter grammars used by ShellGuard
//! behave on real files (EF-03). Results are discussed in
//! `docs/spike-parsing.md`. This is measurement code, not production code.
//!
//! Usage:
//!
//! ```text
//! cargo run --release --example spike_parse -- <dir> [--csv <out.csv>]
//! ```
//!
//! The walk uses the standard library only. `Dockerfile*` files are parsed
//! with [`Grammar::Dockerfile`], `.sh` and `.bash` files with
//! [`Grammar::Bash`], through [`shellguard::ast::parse`]. Symbolic links are
//! not followed. Files are only read as text, never executed (EF-02).
//!
//! Nothing from the analyzed files is printed or written: only paths, sizes,
//! timings, line numbers, Tree-sitter node kinds, Dockerfile instruction
//! names and counts. In the CSV, each row is keyed by the first path
//! component under `<dir>`: the spike corpus stores every file as
//! `<id>/<original name>` (see `spike/collect.sh`).

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use shellguard::ast::{Grammar, parse};
use tree_sitter::{Node, Tree};

/// Dockerfile instruction keywords, as recognized by the text scan.
const KEYWORDS: &[&str] = &[
    "FROM",
    "RUN",
    "CMD",
    "LABEL",
    "MAINTAINER",
    "EXPOSE",
    "ENV",
    "ADD",
    "COPY",
    "ENTRYPOINT",
    "VOLUME",
    "USER",
    "WORKDIR",
    "ARG",
    "ONBUILD",
    "STOPSIGNAL",
    "HEALTHCHECK",
    "SHELL",
];

/// Marks a logical line that does not start with an instruction keyword.
const NOT_AN_INSTRUCTION: &str = "(not an instruction)";

/// Files that were found but not parsed.
#[derive(Default)]
struct Skipped {
    symlinks: usize,
    unreadable: usize,
    binary: usize,
    non_utf8: usize,
}

/// Measurements for one parsed file.
struct FileStats {
    path: PathBuf,
    id: String,
    grammar: Grammar,
    size: usize,
    parse_time: Duration,
    /// `parse` returned `None`.
    parse_failed: bool,
    has_error: bool,
    error_nodes: usize,
    missing_nodes: usize,
    /// 1-based line of the first ERROR or MISSING node.
    first_error_line: Option<usize>,
    /// Dockerfile instruction that contains the first error.
    first_error_instruction: Option<&'static str>,
    /// Node kinds around the first error, e.g. `run_instruction > ERROR(word)`.
    first_error_node: Option<String>,
    /// One context per outermost error node, for the error patterns.
    error_contexts: Vec<String>,
    heredoc_text: bool,
    heredoc_ast: bool,
    /// Dockerfile only: number of `FROM` instructions found by the text scan.
    from_count: usize,
    /// Dockerfile only: instructions found by the text scan.
    instructions_text: usize,
    /// Dockerfile only: top-level instruction nodes (outside any ERROR node).
    instructions_ast: usize,
    /// Dockerfile only: instructions found by the text scan that are not
    /// parsed as a normal instruction node and contain no error themselves,
    /// i.e. instructions swallowed by an earlier error.
    swallowed: usize,
    crlf: bool,
    bom: bool,
    escape_backtick: bool,
    lowercase_instructions: usize,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let (root, csv) = match parse_args(&args) {
        Some(parsed) => parsed,
        None => {
            eprintln!("usage: spike_parse <dir> [--csv <out.csv>]");
            return ExitCode::FAILURE;
        }
    };

    match fs::symlink_metadata(&root) {
        Ok(meta) if meta.is_dir() => {}
        _ => {
            eprintln!("error: {} is not a directory", root.display());
            return ExitCode::FAILURE;
        }
    }

    let mut skipped = Skipped::default();
    let mut files = Vec::new();
    walk(&root, &mut files, &mut skipped);

    let mut stats = Vec::new();
    for (path, grammar) in files {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => {
                skipped.unreadable += 1;
                continue;
            }
        };
        if bytes.contains(&0) {
            skipped.binary += 1;
            continue;
        }
        let Ok(source) = String::from_utf8(bytes) else {
            skipped.non_utf8 += 1;
            continue;
        };
        stats.push(measure(&root, path, grammar, &source));
    }

    print_table(&stats);
    print_summary(&stats, &skipped);

    if let Some(csv) = csv
        && let Err(err) = write_csv(&csv, &stats)
    {
        eprintln!("error: cannot write {}: {err}", csv.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn parse_args(args: &[String]) -> Option<(PathBuf, Option<PathBuf>)> {
    match args {
        [dir] => Some((PathBuf::from(dir), None)),
        [dir, flag, out] if flag == "--csv" => Some((PathBuf::from(dir), Some(PathBuf::from(out)))),
        _ => None,
    }
}

/// Returns the grammar for a file name, or `None` if the file is not analyzed.
fn grammar_for(path: &Path) -> Option<Grammar> {
    let name = path.file_name()?.to_str()?;
    if name.starts_with("Dockerfile") {
        return Some(Grammar::Dockerfile);
    }
    match path.extension()?.to_str()? {
        "sh" | "bash" => Some(Grammar::Bash),
        _ => None,
    }
}

/// Collects analyzable files under `dir`, in path order, without following
/// symbolic links.
fn walk(dir: &Path, out: &mut Vec<(PathBuf, Grammar)>, skipped: &mut Skipped) {
    let Ok(entries) = fs::read_dir(dir) else {
        skipped.unreadable += 1;
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            skipped.unreadable += 1;
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            skipped.symlinks += 1;
        } else if file_type.is_dir() {
            walk(&path, out, skipped);
        } else if file_type.is_file()
            && let Some(grammar) = grammar_for(&path)
        {
            out.push((path, grammar));
        }
    }
}

fn measure(root: &Path, path: PathBuf, grammar: Grammar, source: &str) -> FileStats {
    let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
    let id = relative
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();

    let start = Instant::now();
    let tree = parse(grammar, source);
    let parse_time = start.elapsed();

    let mut stats = FileStats {
        path: relative,
        id,
        grammar,
        size: source.len(),
        parse_time,
        parse_failed: tree.is_none(),
        has_error: false,
        error_nodes: 0,
        missing_nodes: 0,
        first_error_line: None,
        first_error_instruction: None,
        first_error_node: None,
        error_contexts: Vec::new(),
        heredoc_text: false,
        heredoc_ast: false,
        from_count: 0,
        instructions_text: 0,
        instructions_ast: 0,
        swallowed: 0,
        crlf: source.contains("\r\n"),
        bom: source.starts_with('\u{feff}'),
        escape_backtick: false,
        lowercase_instructions: 0,
    };

    let text = match grammar {
        Grammar::Dockerfile => {
            let text = scan_dockerfile_text(source);
            stats.heredoc_text = text.heredoc;
            stats.escape_backtick = text.escape == '`';
            stats.lowercase_instructions = text.lowercase;
            stats.instructions_text = text
                .starts
                .iter()
                .filter(|(_, k)| *k != NOT_AN_INSTRUCTION)
                .count();
            stats.from_count = text.starts.iter().filter(|(_, k)| *k == "FROM").count();
            Some(text)
        }
        Grammar::Bash => {
            stats.heredoc_text = source
                .lines()
                .any(|line| !heredoc_delimiters(line, true).is_empty());
            None
        }
    };

    let Some(tree) = tree else {
        return stats;
    };
    let scan = scan_tree(&tree, grammar);
    stats.has_error = tree.root_node().has_error();
    stats.error_nodes = scan.error_nodes;
    stats.missing_nodes = scan.missing_nodes;
    stats.heredoc_ast = scan.heredoc;
    stats.instructions_ast = scan.clean_instruction_rows.len();

    let owner = |row: usize| -> Option<&'static str> {
        let text = text.as_ref()?;
        text.starts
            .iter()
            .rev()
            .find(|(start, _)| *start <= row)
            .map(|(_, keyword)| *keyword)
    };

    for error in &scan.outer_errors {
        let context = match (grammar, owner(error.row)) {
            (Grammar::Dockerfile, Some(keyword)) => format!("{keyword}: {}", error.context),
            (Grammar::Dockerfile, None) => format!("(no instruction): {}", error.context),
            (Grammar::Bash, _) => error.context.clone(),
        };
        stats.error_contexts.push(context);
    }
    if let Some(first) = scan.outer_errors.iter().min_by_key(|e| (e.row, e.column)) {
        stats.first_error_line = Some(first.row + 1);
        stats.first_error_instruction = owner(first.row);
        stats.first_error_node = Some(first.context.clone());
    }

    if let Some(text) = &text {
        stats.swallowed = count_swallowed(text, &scan);
    }
    stats
}

/// An ERROR or MISSING node that is not inside another ERROR node.
struct OuterError {
    row: usize,
    column: usize,
    context: String,
}

struct TreeScan {
    error_nodes: usize,
    missing_nodes: usize,
    outer_errors: Vec<OuterError>,
    /// Start rows of top-level instruction nodes (children of `source_file`,
    /// so never inside an ERROR node).
    clean_instruction_rows: HashSet<usize>,
    heredoc: bool,
}

fn scan_tree(tree: &Tree, grammar: Grammar) -> TreeScan {
    let mut scan = TreeScan {
        error_nodes: 0,
        missing_nodes: 0,
        outer_errors: Vec::new(),
        clean_instruction_rows: HashSet::new(),
        heredoc: false,
    };
    let heredoc_kinds: &[&str] = match grammar {
        Grammar::Dockerfile => &["heredoc_marker"],
        Grammar::Bash => &["heredoc_redirect"],
    };

    let mut cursor = tree.walk();
    let mut stack: Vec<(Node, bool)> = vec![(tree.root_node(), false)];
    while let Some((node, inside_error)) = stack.pop() {
        let kind = node.kind();
        if heredoc_kinds.contains(&kind) {
            scan.heredoc = true;
        }
        if node.is_missing() {
            scan.missing_nodes += 1;
            if !inside_error {
                scan.outer_errors
                    .push(outer_error(node, format!("MISSING({kind})")));
            }
        }
        if node.is_error() {
            scan.error_nodes += 1;
            if !inside_error {
                let first_child = node.child(0).map_or("(empty)", |c| c.kind());
                scan.outer_errors
                    .push(outer_error(node, format!("ERROR({first_child})")));
            }
        }
        // Only top-level instructions: the grammar also nests an instruction
        // node inside ONBUILD and inside HEALTHCHECK ... CMD.
        let top_level = node.parent().is_some_and(|p| p.kind() == "source_file");
        if grammar == Grammar::Dockerfile && kind.ends_with("_instruction") && top_level {
            scan.clean_instruction_rows
                .insert(node.start_position().row);
        }

        let child_inside_error = inside_error || node.is_error();
        let children: Vec<Node> = node.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push((child, child_inside_error));
        }
    }
    scan
}

fn outer_error(node: Node, what: String) -> OuterError {
    let parent = node.parent().map_or("(root)", |p| p.kind());
    let position = node.start_position();
    OuterError {
        row: position.row,
        column: position.column,
        context: format!("{parent} > {what}"),
    }
}

/// Logical instructions of a Dockerfile, found from the text only.
struct DockerfileText {
    /// (0-based row, keyword) of each logical line start. Lines that do not
    /// start with a keyword are kept as [`NOT_AN_INSTRUCTION`].
    starts: Vec<(usize, &'static str)>,
    heredoc: bool,
    escape: char,
    lowercase: usize,
}

/// Finds instruction starts with a small line scanner that follows the
/// Dockerfile rules: parser directives, comments, empty lines, line
/// continuations (with the active escape character) and heredoc bodies.
fn scan_dockerfile_text(source: &str) -> DockerfileText {
    let mut text = DockerfileText {
        starts: Vec::new(),
        heredoc: false,
        escape: '\\',
        lowercase: 0,
    };
    let lines: Vec<&str> = source
        .split('\n')
        .enumerate()
        .map(|(row, line)| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if row == 0 {
                line.strip_prefix('\u{feff}').unwrap_or(line)
            } else {
                line
            }
        })
        .collect();

    // Parser directives: `# key=value` lines at the very top.
    let mut first_row = 0;
    for line in &lines {
        let Some((key, value)) = parser_directive(line) else {
            break;
        };
        if key.eq_ignore_ascii_case("escape") && value == "`" {
            text.escape = '`';
        }
        first_row += 1;
    }

    let mut in_continuation = false;
    let mut current: Option<&'static str> = None;
    let mut pending: VecDeque<(String, bool)> = VecDeque::new();
    for (row, line) in lines.iter().enumerate().skip(first_row) {
        if let Some((delimiter, strip_tabs)) = pending.front() {
            let candidate = if *strip_tabs {
                line.trim_start_matches('\t')
            } else {
                line
            };
            if candidate == delimiter {
                pending.pop_front();
            }
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !in_continuation {
            let word = trimmed.split_whitespace().next().unwrap_or("");
            current = keyword(word);
            match current {
                Some(keyword) => {
                    text.starts.push((row, keyword));
                    if word != keyword && !keyword.starts_with("CROSS_BUILD") {
                        text.lowercase += 1;
                    }
                }
                None => text.starts.push((row, NOT_AN_INSTRUCTION)),
            }
        }
        if matches!(current, Some("RUN" | "COPY" | "ADD")) {
            let delimiters = heredoc_delimiters(line, false);
            if !delimiters.is_empty() {
                text.heredoc = true;
                pending.extend(delimiters);
            }
        }
        in_continuation = line.trim_end().ends_with(text.escape);
    }
    text
}

fn parser_directive(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix('#')?;
    let (key, value) = rest.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some((key, value.trim()))
}

fn keyword(word: &str) -> Option<&'static str> {
    let upper = word.to_ascii_uppercase();
    if upper.starts_with("CROSS_BUILD") {
        return Some("CROSS_BUILD");
    }
    KEYWORDS.iter().copied().find(|k| *k == upper)
}

/// Returns the heredoc delimiters opened on `line`, with whether `<<-`
/// strips leading tabs. Here-strings (`<<<`) are ignored. Bash allows
/// spaces between `<<` and the word; Dockerfile heredocs do not.
fn heredoc_delimiters(line: &str, allow_space: bool) -> Vec<(String, bool)> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] != b'<' || bytes[i + 1] != b'<' {
            i += 1;
            continue;
        }
        let mut j = i + 2;
        if bytes.get(j) == Some(&b'<') {
            // Here-string: skip all the `<` characters.
            while bytes.get(j) == Some(&b'<') {
                j += 1;
            }
            i = j;
            continue;
        }
        let strip_tabs = bytes.get(j) == Some(&b'-');
        if strip_tabs {
            j += 1;
        }
        if allow_space {
            while matches!(bytes.get(j), Some(b' ' | b'\t')) {
                j += 1;
            }
        }
        let quote = match bytes.get(j) {
            Some(&q @ (b'"' | b'\'')) => {
                j += 1;
                Some(q)
            }
            _ => None,
        };
        let start = j;
        while matches!(bytes.get(j), Some(b) if b.is_ascii_alphanumeric() || *b == b'_') {
            j += 1;
        }
        let valid_start =
            matches!(bytes.get(start), Some(b) if b.is_ascii_alphabetic() || *b == b'_');
        let closed = quote.is_none_or(|q| bytes.get(j) == Some(&q));
        if j > start && valid_start && closed {
            found.push((line[start..j].to_string(), strip_tabs));
        }
        i = j.max(i + 2);
    }
    found
}

/// Counts the instructions that are neither parsed as a normal instruction
/// node nor the origin of an error: they were swallowed by an earlier error.
fn count_swallowed(text: &DockerfileText, scan: &TreeScan) -> usize {
    let error_rows: Vec<usize> = scan.outer_errors.iter().map(|e| e.row).collect();
    let mut swallowed = 0;
    for (index, (row, keyword)) in text.starts.iter().enumerate() {
        if *keyword == NOT_AN_INSTRUCTION || scan.clean_instruction_rows.contains(row) {
            continue;
        }
        let end = text
            .starts
            .get(index + 1)
            .map_or(usize::MAX, |(next, _)| *next);
        let owns_error = error_rows.iter().any(|r| (*row..end).contains(r));
        if !owns_error {
            swallowed += 1;
        }
    }
    swallowed
}

fn grammar_name(grammar: Grammar) -> &'static str {
    match grammar {
        Grammar::Dockerfile => "dockerfile",
        Grammar::Bash => "bash",
    }
}

fn ms(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64() * 1000.0)
}

fn print_table(stats: &[FileStats]) {
    println!(
        "{:<10} {:>8} {:>9} {:>5} {:>5} {:>7} {:>6} {:>7} {:>4} {:>4} {:>9}  path",
        "grammar",
        "bytes",
        "parse_ms",
        "err",
        "ERROR",
        "MISSING",
        "line1",
        "heredoc",
        "FROM",
        "inst",
        "swallowed"
    );
    for s in stats {
        let heredoc = match (s.heredoc_text, s.heredoc_ast) {
            (false, false) => "-",
            (true, true) => "text+ast",
            (true, false) => "text",
            (false, true) => "ast",
        };
        let dockerfile = s.grammar == Grammar::Dockerfile;
        let opt = |value: usize| {
            if dockerfile {
                value.to_string()
            } else {
                "-".to_string()
            }
        };
        println!(
            "{:<10} {:>8} {:>9} {:>5} {:>5} {:>7} {:>6} {:>7} {:>4} {:>4} {:>9}  {}",
            grammar_name(s.grammar),
            s.size,
            ms(s.parse_time),
            if s.parse_failed {
                "fail"
            } else if s.has_error {
                "yes"
            } else {
                "no"
            },
            s.error_nodes,
            s.missing_nodes,
            s.first_error_line
                .map_or("-".to_string(), |l| l.to_string()),
            heredoc,
            opt(s.from_count),
            opt(s.instructions_text),
            opt(s.swallowed),
            s.path.display(),
        );
    }
}

fn percent(part: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        part as f64 * 100.0 / total as f64
    }
}

/// Median (lower middle element) and maximum.
fn p50_max(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    let p50 = times
        .get(times.len().saturating_sub(1) / 2)
        .copied()
        .unwrap_or_default();
    let max = times.last().copied().unwrap_or_default();
    (p50, max)
}

fn print_summary(stats: &[FileStats], skipped: &Skipped) {
    println!();
    println!("== Summary ==");
    println!(
        "skipped: {} symlinks, {} unreadable, {} binary, {} non-UTF-8",
        skipped.symlinks, skipped.unreadable, skipped.binary, skipped.non_utf8
    );
    println!(
        "{:<12} {:>6} {:>11} {:>7} {:>7} {:>8} {:>6} {:>10} {:>10}",
        "grammar", "files", "with_errors", "%", "ERROR", "MISSING", "failed", "p50_ms", "max_ms"
    );
    let groups: [(&str, Option<Grammar>); 3] = [
        ("dockerfile", Some(Grammar::Dockerfile)),
        ("bash", Some(Grammar::Bash)),
        ("all", None),
    ];
    for (name, grammar) in groups {
        let group: Vec<&FileStats> = stats
            .iter()
            .filter(|s| grammar.is_none_or(|g| s.grammar == g))
            .collect();
        let with_errors = group.iter().filter(|s| s.has_error).count();
        let (p50, max) = p50_max(group.iter().map(|s| s.parse_time).collect());
        println!(
            "{:<12} {:>6} {:>11} {:>6.1}% {:>7} {:>8} {:>6} {:>10} {:>10}",
            name,
            group.len(),
            with_errors,
            percent(with_errors, group.len()),
            group.iter().map(|s| s.error_nodes).sum::<usize>(),
            group.iter().map(|s| s.missing_nodes).sum::<usize>(),
            group.iter().filter(|s| s.parse_failed).count(),
            ms(p50),
            ms(max),
        );
    }

    let dockerfiles: Vec<&FileStats> = stats
        .iter()
        .filter(|s| s.grammar == Grammar::Dockerfile)
        .collect();
    let bash: Vec<&FileStats> = stats
        .iter()
        .filter(|s| s.grammar == Grammar::Bash)
        .collect();
    let no_heredoc: Vec<&&FileStats> = dockerfiles.iter().filter(|s| !s.heredoc_text).collect();
    let heredoc: Vec<&&FileStats> = dockerfiles.iter().filter(|s| s.heredoc_text).collect();
    let count =
        |set: &[&&FileStats], f: &dyn Fn(&FileStats) -> bool| set.iter().filter(|s| f(s)).count();

    println!();
    println!("== Dockerfile ==");
    let no_heredoc_errors = count(&no_heredoc, &|s| s.has_error);
    println!(
        "without heredoc (text): {} files, {} with errors ({:.1}%)",
        no_heredoc.len(),
        no_heredoc_errors,
        percent(no_heredoc_errors, no_heredoc.len())
    );
    println!(
        "with heredoc (text):    {} files, {} with a heredoc_marker node, {} with errors",
        heredoc.len(),
        count(&heredoc, &|s| s.heredoc_ast),
        count(&heredoc, &|s| s.has_error)
    );
    println!(
        "heredoc_marker without text heredoc: {}",
        dockerfiles
            .iter()
            .filter(|s| s.heredoc_ast && !s.heredoc_text)
            .count()
    );
    println!(
        "multi-stage (>= 2 FROM): {}",
        dockerfiles.iter().filter(|s| s.from_count >= 2).count()
    );
    let with_errors: Vec<&&FileStats> = dockerfiles.iter().filter(|s| s.has_error).collect();
    let swallowing = count(&with_errors, &|s| s.swallowed > 0);
    println!(
        "files with errors: {}, of which with swallowed instructions: {} ({} instructions swallowed)",
        with_errors.len(),
        swallowing,
        with_errors.iter().map(|s| s.swallowed).sum::<usize>()
    );
    let without_heredoc_swallowing = count(&no_heredoc, &|s| s.has_error && s.swallowed > 0);
    println!(
        "without heredoc and with swallowed instructions: {} of {}",
        without_heredoc_swallowing,
        no_heredoc.len()
    );
    println!(
        "check: error-free files where text scan and AST disagree: {}",
        dockerfiles
            .iter()
            .filter(|s| !s.has_error && s.swallowed > 0)
            .count()
    );
    println!(
        "instructions: {} by text scan, {} parsed as normal instruction nodes",
        dockerfiles
            .iter()
            .map(|s| s.instructions_text)
            .sum::<usize>(),
        dockerfiles
            .iter()
            .map(|s| s.instructions_ast)
            .sum::<usize>()
    );
    println!(
        "edge cases: CRLF {}, BOM {}, escape=` {}, lowercase instructions in {} files",
        dockerfiles.iter().filter(|s| s.crlf).count(),
        dockerfiles.iter().filter(|s| s.bom).count(),
        dockerfiles.iter().filter(|s| s.escape_backtick).count(),
        dockerfiles
            .iter()
            .filter(|s| s.lowercase_instructions > 0)
            .count()
    );

    println!();
    println!("== Bash ==");
    println!(
        "heredoc: {} by text, {} with a heredoc_redirect node; CRLF {}, BOM {}",
        bash.iter().filter(|s| s.heredoc_text).count(),
        bash.iter().filter(|s| s.heredoc_ast).count(),
        bash.iter().filter(|s| s.crlf).count(),
        bash.iter().filter(|s| s.bom).count()
    );

    for (name, group) in [("Dockerfile", &dockerfiles), ("Bash", &bash)] {
        println!();
        println!("== Top error contexts ({name}): outermost error nodes / files ==");
        let mut contexts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for s in group.iter() {
            let mut seen = HashSet::new();
            for context in &s.error_contexts {
                let entry = contexts.entry(context.as_str()).or_default();
                entry.0 += 1;
                if seen.insert(context.as_str()) {
                    entry.1 += 1;
                }
            }
        }
        let mut sorted: Vec<(&str, (usize, usize))> = contexts.into_iter().collect();
        sorted.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(b.1.0.cmp(&a.1.0)).then(a.0.cmp(b.0)));
        for (context, (nodes, files)) in sorted.iter().take(15) {
            println!("{nodes:>5} {files:>5}  {context}");
        }
    }
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn write_csv(path: &Path, stats: &[FileStats]) -> io::Result<()> {
    let mut out = BufWriter::new(fs::File::create(path)?);
    writeln!(
        out,
        "id,grammar,size_bytes,parse_us,parse_failed,has_error,error_nodes,missing_nodes,\
         first_error_line,first_error_instruction,first_error_node,heredoc_text,heredoc_ast,\
         from_count,instructions_text,instructions_ast,swallowed,crlf,bom,escape_backtick,\
         lowercase_instructions"
    )?;
    for s in stats {
        let dockerfile = s.grammar == Grammar::Dockerfile;
        let opt = |value: usize| {
            if dockerfile {
                value.to_string()
            } else {
                String::new()
            }
        };
        let mut row = String::new();
        let _ = write!(
            row,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            csv_field(&s.id),
            grammar_name(s.grammar),
            s.size,
            s.parse_time.as_micros(),
            s.parse_failed,
            s.has_error,
            s.error_nodes,
            s.missing_nodes,
            s.first_error_line.map_or(String::new(), |l| l.to_string()),
            s.first_error_instruction.unwrap_or(""),
            csv_field(s.first_error_node.as_deref().unwrap_or("")),
            s.heredoc_text,
            s.heredoc_ast,
            opt(s.from_count),
            opt(s.instructions_text),
            opt(s.instructions_ast),
            opt(s.swallowed),
            s.crlf,
            s.bom,
            s.escape_backtick,
            opt(s.lowercase_instructions),
        );
        writeln!(out, "{row}")?;
    }
    out.flush()
}
