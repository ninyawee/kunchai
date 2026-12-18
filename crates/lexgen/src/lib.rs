//! `kunchai-lexgen`: turns upstream files into the snapshots in `data/sources/`, and those
//! snapshots into `data/lexicon.bin` (docs/spec.md, Lexicon).
//!
//! Each command is a module: `snapshot <source>` lives under `snapshot/`, one file per source;
//! `build` under `compile/`. The binary is `main.rs`, which only calls [`run`]; other crates
//! build the lexicon with [`build_lexicon`].

mod args;
mod candidates;
mod compile;
mod snapshot;
mod tsv;

pub use compile::pipeline::{Report, Settings, ToneSource};
pub use compile::{build_lexicon, write_lexicon};

const USAGE: &str = "\
usage:
  kunchai-lexgen snapshot <source> [flags]   make data/sources/<source>.tsv from upstream files
  kunchai-lexgen build [flags]               make data/lexicon.bin from data/sources/

snapshot sources:
  wiktionary --en <kaikki English-edition Thai jsonl> --th <kaikki Thai-edition jsonl> --out <tsv>
  words --words <words_th.txt> --countries <countries_th.txt> --provinces <provinces.json> --out <tsv>
  tnc --unigram <tnc_freq.txt> --bigram <201705_2gram.txt> --words <words.tsv> --extra <extra.tsv>
      [--min-count 5] --out-unigram <tsv> --out-bigram <tsv>
  vistec --train <VISTEC-TP-TH-2021 train file> --words <words.tsv> --extra <extra.tsv>
      [--min-count 2] --out-unigram <tsv> --out-bigram <tsv>
  (tnc and vistec keep counts only for the words of words.tsv and extra.tsv)
  volubilis --xlsx <VOLUBILIS Database.xlsx> --out <tsv>

build flags:
  --sources <dir>             default data/sources
  --out <file>                default data/lexicon.bin
  --min-formal-pair <count>   drop formal pairs below this count (default 5)
  --min-casual-pair <count>   drop casual pairs below this count (default 2)";

/// Runs one command line (without the program name), as the binary does.
pub fn run(args: &[String]) -> Result<(), String> {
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
