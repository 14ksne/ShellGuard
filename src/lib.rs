//! ShellGuard: static security analyzer for Dockerfiles and their
//! associated Shell scripts.
//!
//! The pipeline follows the architecture described in
//! `docs/specs/ShellGuard_Functional_Technical_Specification.md`:
//! `scanner` -> `ast` -> `context` -> `rules` -> `report`.
//! `rules` emits [`finding::Finding`]s, which `report` consumes.

pub mod ast;
pub mod context;
pub mod finding;
pub mod report;
pub mod rules;
pub mod scanner;
