//! `kunchai-lexgen`: turns upstream files into the snapshots in `data/sources/`, and those
//! snapshots into `data/lexicon.bin` (docs/spec.md, Lexicon).
//!
//! Each command is a module: `snapshot <source>` lives under `snapshot/`, one file per source;
//! `build` under `compile/`.

mod args;
mod compile;
mod snapshot;
mod tsv;

use std::process::ExitCode;

const USAGE: &str = "\
usage:
  kunchai-lexgen snapshot <source> [flags]   make data/sources/<source>.tsv from upstream files
  kunchai-lexgen build [flags]               make data/lexicon.bin from data/sources/

snapshot sources:
  wiktionary --en <kaikki English-edition Thai jsonl> --th <kaikki Thai-edition jsonl> --out <tsv>
  words --words <words_th.txt> --countries <countries_th.txt> --provinces <provinces.json> --out <tsv>
  tnc --unigram <tnc_freq.txt> --bigram <201705_2gram.txt> [--min-count 12]
      --out-unigram <tsv> --out-bigram <tsv>
  vistec --train <VISTEC-TP-TH-2021 train file> [--min-count 2] --out-unigram <tsv> --out-bigram <tsv>
  volubilis --xlsx <VOLUBILIS Database.xlsx> --out <tsv>

build flags:
  --sources <dir>             default data/sources
  --out <file>                default data/lexicon.bin
  --min-formal-pair <count>   drop formal pairs below this count (default 12)
  --min-casual-pair <count>   drop casual pairs below this count (default 2)";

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
        "build" => compile::run(rest),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command `{other}`\n{USAGE}")),
    }
}

/// The usage text, for subcommands that report a bad call.
pub fn usage() -> &'static str {
    USAGE
}
