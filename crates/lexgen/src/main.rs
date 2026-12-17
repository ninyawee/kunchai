//! `kunchai-lexgen`: turns upstream files into the snapshots in `data/sources/`, and those
//! snapshots into `data/lexicon.bin` (docs/spec.md, Lexicon).
//!
//! Each command is a module: `snapshot <source>` lives under `snapshot/`, one file per source.

mod args;
mod snapshot;

use std::process::ExitCode;

const USAGE: &str = "\
usage:
  kunchai-lexgen snapshot <source> [flags]   make data/sources/<source>.tsv from upstream files
  kunchai-lexgen build                       make data/lexicon.bin from data/sources/

snapshot sources:
  wiktionary --en <kaikki English-edition Thai jsonl> --th <kaikki Thai-edition jsonl> --out <tsv>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("kunchai-lexgen: {cause}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some((command, rest)) = args.split_first() else {
        return Err(format!("no command given\n{USAGE}"));
    };
    match command.as_str() {
        "snapshot" => snapshot::run(rest),
        "build" => Err(not_built("build")),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command `{other}`\n{USAGE}")),
    }
}

/// The error for a command the spec names but this crate does not do yet.
pub fn not_built(command: &str) -> String {
    format!("`{command}` is not built yet (docs/spec.md, Lexicon)")
}

/// The usage text, for subcommands that report a bad call.
pub fn usage() -> &'static str {
    USAGE
}
