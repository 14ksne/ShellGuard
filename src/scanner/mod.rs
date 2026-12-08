//! Discovery of the files to analyze: `Dockerfile*`, `.sh`, `.bash`
//! and scripts with a Bash shebang (EF-01).
//!
//! [`classify`] decides from a path and a first line whether a file is
//! analyzed and with which [`Grammar`]. [`SourceFile`] reads such a file as
//! text, never executing it (EF-02), and parses it into a [`ParsedFile`].
//! Walking directories is not done here.
//!
//! # Classification (`docs/decisions.md` §3)
//!
//! Rules are checked in this order:
//!
//! 1. A file name starting with `Dockerfile` is a Dockerfile. This is the
//!    `Dockerfile*` rule of the CdC, kept as written: it is case-sensitive,
//!    so `dockerfile` and `app.Dockerfile` are not matched, and it also
//!    matches documentation such as `Dockerfile.md`. Whether to exclude such
//!    files is still an open point (`docs/spike-parsing.md` §7).
//! 2. A `.sh` or `.bash` extension (case-sensitive) is Bash, whatever the
//!    first line says. A zsh or PowerShell shebang in such a file is recorded
//!    as a syntax limit by the caller, not here.
//! 3. A file without extension (dotfiles such as `.bashrc` included) is Bash
//!    only if its first line is an accepted shebang.
//! 4. Anything else is not analyzed, e.g. `run.py` even with a Bash shebang.
//!
//! Accepted shebangs: `#!/bin/bash` and `#!/usr/bin/env bash`, optionally
//! with whitespace after `#!`, with arguments (`#!/bin/bash -eu`) and with a
//! trailing `\r` (CRLF line endings). Everything else is rejected, including
//! `#!/usr/bin/bash`, `#!/usr/local/bin/bash`, `#!/usr/bin/env -S bash`,
//! `sh`, `zsh` (directly or through `env`), `bash5`, and a byte order mark
//! before `#!`.
//!
//! # Reading
//!
//! [`SourceFile::read`] refuses a symbolic link (it is not followed), a path
//! that is not a regular file (a FIFO would block the read forever), a file
//! that cannot be read, a binary file (NUL byte) and a non-UTF-8 file.
//!
//! Two symlink cases are left to the directory walker, which knows the
//! scanned root:
//!
//! - Only the last component of the path is checked. A symlinked parent
//!   folder is followed, so "never read outside the scanned root" must be
//!   enforced by the walker (by not descending into symlinked folders).
//! - The file type is checked before the file is opened. If the file is
//!   replaced by a symlink or a FIFO in between (TOCTOU), the replacement is
//!   read. Closing this gap needs `O_NOFOLLOW`, which the standard library
//!   does not expose without an extra crate.

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::ast::{BashParser, DockerfileParser, Grammar, ParseError, ParsedFile, Parser};

/// Returns the grammar to analyze `path` with, or `None` if the file is not
/// analyzed.
///
/// `first_line` is the start of the file: anything after the first `\n` is
/// ignored. It is only used for files without extension. See the module
/// documentation for the rules.
pub fn classify(path: &Path, first_line: &str) -> Option<Grammar> {
    let name = path.file_name()?;
    if name.as_encoded_bytes().starts_with(b"Dockerfile") {
        return Some(Grammar::Dockerfile);
    }
    match path.extension() {
        Some(ext) if ext == OsStr::new("sh") || ext == OsStr::new("bash") => Some(Grammar::Bash),
        Some(_) => None,
        None if is_bash_shebang(first_line) => Some(Grammar::Bash),
        None => None,
    }
}

/// Returns `true` if the first line of `text` is `#!/bin/bash` or
/// `#!/usr/bin/env bash`, optionally with arguments.
///
/// Splitting on ASCII whitespace also accepts whitespace after `#!` and a
/// trailing `\r`.
fn is_bash_shebang(text: &str) -> bool {
    let line = text.split('\n').next().unwrap_or_default();
    let Some(command) = line.strip_prefix("#!") else {
        return false;
    };
    let mut words = command.split_ascii_whitespace();
    match words.next() {
        Some("/bin/bash") => true,
        Some("/usr/bin/env") => words.next() == Some("bash"),
        _ => false,
    }
}

/// A file selected for analysis, with the grammar it is parsed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: PathBuf,
    pub grammar: Grammar,
}

impl SourceFile {
    /// Reads the file as UTF-8 text, without following a symbolic link.
    pub fn read(&self) -> Result<String, ReadError> {
        let path = &self.path;
        let metadata = fs::symlink_metadata(path).map_err(|error| self.unreadable(&error))?;
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return Err(ReadError::Symlink { path: path.clone() });
        }
        if !file_type.is_file() {
            return Err(ReadError::NotAFile { path: path.clone() });
        }
        let bytes = fs::read(path).map_err(|error| self.unreadable(&error))?;
        // NUL is valid UTF-8: check it first, so binary files are reported
        // as binary.
        if bytes.contains(&0) {
            return Err(ReadError::Binary { path: path.clone() });
        }
        String::from_utf8(bytes).map_err(|_| ReadError::NonUtf8 { path: path.clone() })
    }

    /// Reads the file and parses it with the parser of its grammar.
    ///
    /// A file with syntax errors is still returned: check
    /// [`ParsedFile::is_partial`].
    pub fn parse(&self) -> Result<ParsedFile, SourceError> {
        let source = self.read()?;
        let parsed = match self.grammar {
            Grammar::Bash => BashParser.parse_file(self.path.clone(), source),
            Grammar::Dockerfile => DockerfileParser.parse_file(self.path.clone(), source),
        }?;
        Ok(parsed)
    }

    fn unreadable(&self, error: &io::Error) -> ReadError {
        ReadError::Unreadable {
            path: self.path.clone(),
            kind: error.kind(),
            reason: error.to_string(),
        }
    }
}

/// Why a file could not be read as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The path is a symbolic link: it is not followed.
    Symlink { path: PathBuf },
    /// The path is not a regular file (directory, FIFO, device...).
    NotAFile { path: PathBuf },
    /// The file system refused the access (missing file, permissions...).
    Unreadable {
        path: PathBuf,
        kind: io::ErrorKind,
        reason: String,
    },
    /// The file contains a NUL byte.
    Binary { path: PathBuf },
    /// The file is not valid UTF-8.
    NonUtf8 { path: PathBuf },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Symlink { path } => {
                write!(f, "{} is a symbolic link: not followed", path.display())
            }
            ReadError::NotAFile { path } => {
                write!(f, "{} is not a regular file", path.display())
            }
            ReadError::Unreadable { path, reason, .. } => {
                write!(f, "cannot read {}: {reason}", path.display())
            }
            ReadError::Binary { path } => {
                write!(f, "{} is a binary file (NUL byte)", path.display())
            }
            ReadError::NonUtf8 { path } => {
                write!(f, "{} is not valid UTF-8", path.display())
            }
        }
    }
}

impl std::error::Error for ReadError {}

/// Why a [`SourceFile`] could not be turned into a [`ParsedFile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    Read(ReadError),
    Parse(ParseError),
}

impl From<ReadError> for SourceError {
    fn from(error: ReadError) -> Self {
        SourceError::Read(error)
    }
}

impl From<ParseError> for SourceError {
    fn from(error: ParseError) -> Self {
        SourceError::Parse(error)
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::Read(error) => error.fmt(f),
            SourceError::Parse(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for SourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SourceError::Read(error) => Some(error),
            SourceError::Parse(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // ---- Classification ----

    fn kind(path: &str, first_line: &str) -> Option<Grammar> {
        classify(Path::new(path), first_line)
    }

    #[test]
    fn dockerfile_star_names_are_dockerfiles() {
        for name in [
            "Dockerfile",
            "Dockerfile.prod",
            "Dockerfile-py3",
            "Dockerfile.txt",
            "Dockerfile.md",
            "Dockerfile.sh",
            "build/Dockerfile",
        ] {
            for first_line in ["", "FROM alpine", "#!/bin/zsh"] {
                assert_eq!(
                    kind(name, first_line),
                    Some(Grammar::Dockerfile),
                    "{name} {first_line:?}"
                );
            }
        }
    }

    #[test]
    fn other_dockerfile_spellings_are_not_matched() {
        for name in [
            "dockerfile",
            "app.Dockerfile",
            "Containerfile",
            "my-Dockerfile",
        ] {
            assert_eq!(kind(name, ""), None, "{name}");
        }
    }

    #[test]
    fn sh_and_bash_extensions_are_bash_whatever_the_first_line() {
        for name in ["run.sh", "lib/setup.bash", ".hidden.sh"] {
            for first_line in ["", "echo hi", "#!/bin/sh", "#!/bin/zsh", "#!/usr/bin/pwsh"] {
                assert_eq!(
                    kind(name, first_line),
                    Some(Grammar::Bash),
                    "{name} {first_line:?}"
                );
            }
        }
    }

    #[test]
    fn other_extensions_are_not_analyzed_even_with_a_bash_shebang() {
        for name in [
            "run.SH", "run.Bash", "run.zsh", "run.ps1", "app.py", "file.",
        ] {
            assert_eq!(kind(name, "#!/bin/bash"), None, "{name}");
        }
    }

    #[test]
    fn extensionless_files_with_an_accepted_shebang_are_bash() {
        for first_line in [
            "#!/bin/bash",
            "#!/bin/bash\n",
            "#!/bin/bash\necho hi\n",
            "#!/bin/bash -eu",
            "#!/bin/bash -e -o pipefail",
            "#!/bin/bash\r",
            "#!/bin/bash\r\necho hi\r\n",
            "#! /bin/bash",
            "#!/usr/bin/env bash",
            "#!/usr/bin/env  bash",
            "#!/usr/bin/env bash -e",
            "#!/usr/bin/env bash\r\n",
            "#! /usr/bin/env bash",
        ] {
            assert_eq!(
                kind("entrypoint", first_line),
                Some(Grammar::Bash),
                "{first_line:?}"
            );
        }
        assert_eq!(kind("scripts/.bashrc", "#!/bin/bash"), Some(Grammar::Bash));
    }

    #[test]
    fn extensionless_file_with_a_zsh_shebang_is_not_analyzed() {
        assert_eq!(kind("entrypoint", "#!/bin/zsh"), None);
        assert_eq!(kind("entrypoint", "#!/usr/bin/env zsh"), None);
    }

    #[test]
    fn extensionless_files_with_other_first_lines_are_not_analyzed() {
        for first_line in [
            "",
            "echo hi",
            "#!",
            "# /bin/bash",
            " #!/bin/bash",
            "\u{feff}#!/bin/bash",
            "echo hi\n#!/bin/bash",
            "#!/usr/bin/bash",
            "#!/usr/local/bin/bash",
            "#!/bin/bash5",
            "#!/bin/sh",
            "#!/usr/bin/env",
            "#!/usr/bin/env -S bash",
            "#!/usr/bin/env bash5",
            "#!/usr/bin/env sh",
            "#!/usr/bin/env pwsh",
            "#!/usr/bin/python3",
        ] {
            assert_eq!(kind("entrypoint", first_line), None, "{first_line:?}");
        }
    }

    #[test]
    fn paths_without_a_file_name_are_not_analyzed() {
        assert_eq!(kind("/", "#!/bin/bash"), None);
        assert_eq!(kind("..", "#!/bin/bash"), None);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_file_names_are_classified() {
        use std::os::unix::ffi::OsStrExt;
        let dockerfile = Path::new(OsStr::from_bytes(b"Dockerfile.\xff"));
        assert_eq!(classify(dockerfile, ""), Some(Grammar::Dockerfile));
        let script = Path::new(OsStr::from_bytes(b"\xff.sh"));
        assert_eq!(classify(script, ""), Some(Grammar::Bash));
    }

    // ---- Reading and parsing ----

    /// A temporary folder, removed when dropped. Files written in it are
    /// only read, never executed.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(test: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "shellguard-scanner-{}-{}-{test}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn bash_file(path: PathBuf) -> SourceFile {
        SourceFile {
            path,
            grammar: Grammar::Bash,
        }
    }

    #[test]
    fn read_returns_the_text() {
        let dir = TempDir::new("read_text");
        let path = dir.file("run.sh", b"#!/bin/bash\necho \"h\xc3\xa9\"\n");
        assert_eq!(
            bash_file(path).read(),
            Ok("#!/bin/bash\necho \"hé\"\n".to_string())
        );
    }

    #[test]
    fn read_accepts_an_empty_file() {
        let dir = TempDir::new("read_empty");
        let path = dir.file("empty.sh", b"");
        assert_eq!(bash_file(path).read(), Ok(String::new()));
    }

    #[test]
    fn read_reports_a_missing_file_as_unreadable() {
        let dir = TempDir::new("read_missing");
        let path = dir.0.join("missing.sh");
        match bash_file(path.clone()).read() {
            Err(ReadError::Unreadable {
                path: error_path,
                kind,
                ..
            }) => {
                assert_eq!(error_path, path);
                assert_eq!(kind, io::ErrorKind::NotFound);
            }
            other => panic!("expected Unreadable, got {other:?}"),
        }
    }

    #[test]
    fn read_refuses_a_directory() {
        let dir = TempDir::new("read_dir");
        let path = dir.0.join("folder.sh");
        fs::create_dir(&path).unwrap();
        assert_eq!(
            bash_file(path.clone()).read(),
            Err(ReadError::NotAFile { path })
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_refuses_a_device() {
        let path = PathBuf::from("/dev/null");
        assert_eq!(
            bash_file(path.clone()).read(),
            Err(ReadError::NotAFile { path })
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_refuses_symlinks_without_following_them() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new("read_symlink");
        let target = dir.file("target.sh", b"echo hi\n");
        let cases = [
            (target.clone(), dir.0.join("to_file.sh")),
            (dir.0.clone(), dir.0.join("to_dir.sh")),
            (dir.0.join("missing.sh"), dir.0.join("dangling.sh")),
        ];
        for (target, link) in cases {
            symlink(&target, &link).unwrap();
            assert_eq!(
                bash_file(link.clone()).read(),
                Err(ReadError::Symlink { path: link })
            );
        }
    }

    #[test]
    fn read_refuses_binary_files() {
        let dir = TempDir::new("read_binary");
        // Valid UTF-8 with a NUL byte, and invalid UTF-8 with a NUL byte:
        // both are binary.
        for (name, contents) in [
            ("nul.sh", &b"#!/bin/bash\n\0echo hi\n"[..]),
            ("nul_and_invalid.sh", &b"\xff\0\xfe"[..]),
        ] {
            let path = dir.file(name, contents);
            assert_eq!(
                bash_file(path.clone()).read(),
                Err(ReadError::Binary { path })
            );
        }
    }

    #[test]
    fn read_refuses_non_utf8_files() {
        let dir = TempDir::new("read_non_utf8");
        let path = dir.file("latin1.sh", b"echo \"caf\xe9\"\n");
        assert_eq!(
            bash_file(path.clone()).read(),
            Err(ReadError::NonUtf8 { path })
        );
    }

    #[test]
    fn read_errors_explain_what_failed() {
        let path = PathBuf::from("run.sh");
        let cases = [
            (
                ReadError::Symlink { path: path.clone() },
                "run.sh is a symbolic link: not followed",
            ),
            (
                ReadError::NotAFile { path: path.clone() },
                "run.sh is not a regular file",
            ),
            (
                ReadError::Unreadable {
                    path: path.clone(),
                    kind: io::ErrorKind::PermissionDenied,
                    reason: "permission denied".to_string(),
                },
                "cannot read run.sh: permission denied",
            ),
            (
                ReadError::Binary { path: path.clone() },
                "run.sh is a binary file (NUL byte)",
            ),
            (ReadError::NonUtf8 { path }, "run.sh is not valid UTF-8"),
        ];
        for (error, message) in cases {
            assert_eq!(error.to_string(), message);
            assert_eq!(SourceError::from(error).to_string(), message);
        }
    }

    #[test]
    fn parse_uses_the_bash_parser() {
        let dir = TempDir::new("parse_bash");
        let source = "#!/bin/bash\necho \"$HOME\"\n";
        let path = dir.file("run.sh", source.as_bytes());
        let file = bash_file(path.clone()).parse().unwrap();
        assert_eq!(file.path, path);
        assert_eq!(file.grammar, Grammar::Bash);
        assert_eq!(file.source, source);
        assert_eq!(file.tree.root_node().kind(), "program");
        assert!(!file.is_partial());
    }

    #[test]
    fn parse_uses_the_dockerfile_parser() {
        let dir = TempDir::new("parse_dockerfile");
        let path = dir.file("Dockerfile", b"FROM alpine:3.20\nUSER app\n");
        let source_file = SourceFile {
            path: path.clone(),
            grammar: Grammar::Dockerfile,
        };
        let file = source_file.parse().unwrap();
        assert_eq!(file.path, path);
        assert_eq!(file.grammar, Grammar::Dockerfile);
        assert_eq!(file.tree.root_node().kind(), "source_file");
        assert!(!file.is_partial());
    }

    #[test]
    fn parse_returns_partial_files() {
        let dir = TempDir::new("parse_partial");
        let path = dir.file("broken.sh", b"echo ok\nif then fi (\n");
        let file = bash_file(path).parse().unwrap();
        assert!(file.is_partial());
        assert_eq!(
            file.syntax_limit().map(|limit| limit.location.line),
            Some(2)
        );
    }

    #[test]
    fn parse_reports_read_errors() {
        let dir = TempDir::new("parse_read_error");
        let path = dir.file("nul.sh", b"echo\0");
        assert_eq!(
            bash_file(path.clone()).parse().unwrap_err(),
            SourceError::Read(ReadError::Binary { path })
        );
    }
}
