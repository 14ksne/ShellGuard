//! ShellGuard CLI entry point (EF-11).

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "shellguard", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Scan a directory containing Dockerfiles and Shell scripts.
    Scan {
        /// Directory to scan.
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Command::Scan { path } => {
            println!(
                "shellguard: scanning {} (not implemented yet)",
                path.display()
            );
        }
    }
}
