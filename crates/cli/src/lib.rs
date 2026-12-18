//! `kunchai`, the command line over kunchai-core (docs/spec.md, "Command line"): show the
//! candidates for a line, convert lines as they are typed, and run the evaluation set.
//!
//! Everything is here in the library so that it can be tested with any engine; `main.rs`
//! only connects it to the process. `run_gates` is what a test uses to hold the real lexicon
//! to the spec's gates.

pub mod args;
pub mod chunks;
pub mod eval;
pub mod gold;
pub mod locate;
pub mod print;

pub use eval::{Gates, run_gates};

use args::{Command, EngineChoice, Invocation};
use kunchai_core::convert::Convert;
use kunchai_core::decode::Weights;
use kunchai_core::engine::Engine;
use kunchai_core::toy::ToyEngine;
use std::io::{self, BufRead, Write};
use std::path::Path;

/// Exit code: the command did what it was asked.
pub const EXIT_OK: u8 = 0;
/// Exit code: `eval --gate` ran and a gate is not met.
pub const EXIT_GATE_NOT_MET: u8 = 1;
/// Exit code: the command line is wrong, or a file it names cannot be used.
pub const EXIT_FAILED: u8 = 2;

/// Where a command reads and writes.
pub struct Streams<'a> {
    pub input: &'a mut dyn BufRead,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// Whether `repl` shows a prompt before each line: true when a person is typing.
    pub prompt: bool,
}

/// Runs the command line `args` (without the program name) and returns the exit code. `env`
/// looks up an environment variable.
pub fn run(args: &[String], env: &dyn Fn(&str) -> Option<String>, streams: &mut Streams) -> u8 {
    let failure = match run_command(args, env, streams) {
        Ok(code) => return code,
        Err(failure) => failure,
    };
    let message = match failure {
        // The reader of our output went away, as in `kunchai eval ... | head`.
        Failure::Io(error) if error.kind() == io::ErrorKind::BrokenPipe => return EXIT_OK,
        Failure::Io(error) => error.to_string(),
        Failure::Usage(why) => format!("{why}\n{}", args::USAGE),
        Failure::Fatal(why) => why,
    };
    // Nothing more can be done if standard error is closed too.
    let _ = writeln!(streams.err, "kunchai: {message}");
    EXIT_FAILED
}

enum Failure {
    /// The command line is wrong.
    Usage(String),
    /// A file the command needs cannot be used.
    Fatal(String),
    /// Reading the input or writing the output failed.
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Failure {
        Failure::Io(error)
    }
}

fn run_command(
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    streams: &mut Streams,
) -> Result<u8, Failure> {
    let Invocation {
        command,
        engine,
        weights,
    } = args::parse(args).map_err(Failure::Usage)?;
    let weights = weights_with(&weights).map_err(Failure::Usage)?;
    match command {
        Command::Help => writeln!(streams.out, "{}", args::USAGE)?,
        Command::Decode { line } => {
            let loaded = load(&engine, &weights, env, streams.err)?;
            print::decode(
                &chunks::convert_line(loaded.engine.as_ref(), &line),
                streams.out,
            )?;
        }
        Command::Repl => {
            let loaded = load(&engine, &weights, env, streams.err)?;
            repl(loaded.engine.as_ref(), streams)?;
        }
        Command::Eval {
            gold,
            gate,
            half,
            completions,
            tones,
        } => {
            let mut cases = eval::load(&gold).map_err(Failure::Fatal)?;
            if let Some(half) = half {
                cases.retain(|case| half.holds(case.line));
            }
            // The tone measure asks the engine how it reads each expected text, which only
            // the real engine can say: asked for first, so that nothing is printed when it
            // cannot be had.
            let real = match tones {
                true => Some(real_engine(&engine, &weights, env, "`--tones`")?),
                false => None,
            };
            let loaded = load(&engine, &weights, env, streams.err)?;
            let report = eval::run(loaded.engine.as_ref(), &cases);
            let gates = Gates::of(&report);
            let heading = format!(
                "{}{}: {} cases, engine: {}",
                gold.display(),
                half.map(|half| format!(" ({})", half.name()))
                    .unwrap_or_default(),
                cases.len(),
                loaded.name
            );
            print::report(&heading, &report, &gates, streams.out)?;
            if completions {
                let measure = eval::measure_completions(loaded.engine.as_ref(), &cases);
                print::completions(&measure, streams.out)?;
            }
            if let Some(real) = &real {
                print::tones(&eval::measure_tones(real, &cases), streams.out)?;
            }
            if gate && !gates.met() {
                streams.out.flush()?;
                if let Some(why) = &loaded.missing {
                    let why = why.lines().next().unwrap_or_default();
                    writeln!(
                        streams.err,
                        "CAUSE: no lexicon was loaded, so nothing was converted: {why}"
                    )?;
                }
                for cause in &gates.causes {
                    writeln!(streams.err, "{cause}")?;
                }
                return Ok(EXIT_GATE_NOT_MET);
            }
        }
        Command::Explain { latin, thai } => {
            let engine = real_engine(&engine, &weights, env, "`explain`")?;
            print::explain(&engine, &latin, thai.as_deref(), streams.out)?;
        }
    }
    Ok(EXIT_OK)
}

/// The real engine over the lexicon the command line chose, for `what`, which cannot do
/// with another.
fn real_engine(
    choice: &EngineChoice,
    weights: &Weights,
    env: &dyn Fn(&str) -> Option<String>,
    what: &str,
) -> Result<Engine, Failure> {
    let path = match choice {
        EngineChoice::Toy => {
            return Err(Failure::Usage(format!(
                "{what} needs the real engine, not `--toy`"
            )));
        }
        EngineChoice::Lexicon(path) => path.clone(),
        EngineChoice::Search => {
            locate::find(env, &|path| path.is_file()).map_err(Failure::Fatal)?
        }
    };
    engine_over(&path, weights).map_err(Failure::Fatal)
}

/// The default weights with the fields named on the command line changed.
fn weights_with(changes: &[(String, f32)]) -> Result<Weights, String> {
    let mut weights = Weights::default();
    for (name, value) in changes {
        let field = match name.as_str() {
            "casual_share" => &mut weights.casual_share,
            "count_floor" => &mut weights.count_floor,
            "backoff_cost" => &mut weights.backoff_cost,
            "word_cost" => &mut weights.word_cost,
            "spelling_weight" => &mut weights.spelling_weight,
            "penalty_weight" => &mut weights.penalty_weight,
            "end_weight" => &mut weights.end_weight,
            "memory_margin" => &mut weights.memory_margin,
            "memory_once" => &mut weights.memory_once,
            "complete_cost" => &mut weights.complete_cost,
            "complete_syllable_cost" => &mut weights.complete_syllable_cost,
            "tone_cost" => &mut weights.tone_cost,
            other => return Err(format!("`--weight`: Weights has no field `{other}`")),
        };
        *field = *value;
    }
    Ok(weights)
}

/// Reads lines until the input ends and prints the conversion of each.
fn repl(engine: &dyn Convert, streams: &mut Streams) -> io::Result<()> {
    let mut line = String::new();
    loop {
        if streams.prompt {
            write!(streams.out, "> ")?;
            streams.out.flush()?;
        }
        line.clear();
        if streams.input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let typed = line.trim_end_matches(['\n', '\r']);
        writeln!(
            streams.out,
            "{}",
            chunks::joined(&chunks::convert_line(engine, typed))
        )?;
        streams.out.flush()?;
    }
}

/// The engine a command runs with.
struct Loaded {
    engine: Box<dyn Convert>,
    /// How a report names it.
    name: String,
    /// Why there is no lexicon behind it, when the search for one came up empty.
    missing: Option<String>,
}

/// Builds the engine the command line asked for. A lexicon named with `--lexicon` has to
/// load. A lexicon that is only searched for may be missing or unreadable: the command then
/// runs with an engine that converts nothing, as the input method does, and says so.
fn load(
    choice: &EngineChoice,
    weights: &Weights,
    env: &dyn Fn(&str) -> Option<String>,
    err: &mut dyn Write,
) -> Result<Loaded, Failure> {
    let searched = match choice {
        EngineChoice::Toy => {
            return Ok(Loaded {
                engine: Box::new(ToyEngine::new()),
                name: "toy".into(),
                missing: None,
            });
        }
        EngineChoice::Lexicon(path) => {
            let engine = engine_over(path, weights).map_err(Failure::Fatal)?;
            return Ok(Loaded {
                engine: Box::new(engine),
                name: path.display().to_string(),
                missing: None,
            });
        }
        EngineChoice::Search => locate::find(env, &|path| path.is_file()),
    };
    let why =
        match searched.and_then(|path| engine_over(&path, weights).map(|engine| (path, engine))) {
            Ok((path, engine)) => {
                return Ok(Loaded {
                    engine: Box::new(engine),
                    name: path.display().to_string(),
                    missing: None,
                });
            }
            Err(why) => why,
        };
    writeln!(err, "kunchai: {why}")?;
    writeln!(
        err,
        "kunchai: running with no lexicon: nothing converts, every word stays as typed"
    )?;
    Ok(Loaded {
        engine: Box::new(kunchai_ffi::host::NoEngine),
        name: "none (no lexicon loaded)".into(),
        missing: Some(why),
    })
}

/// Reads a lexicon file and builds the real engine over it.
fn engine_over(path: &Path, weights: &Weights) -> Result<Engine, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Engine::with_weights(&bytes, weights.clone()).map_err(|e| format!("{}: {e}", path.display()))
}
