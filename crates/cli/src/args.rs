//! The command line's arguments (docs/spec.md, "Command line").

use std::path::PathBuf;

pub const USAGE: &str = "\
usage:
  kunchai decode <latin>...   print the candidates for each word, then the converted line
  kunchai repl                read lines, print the conversion of each
  kunchai eval <gold.tsv>     run the evaluation set and report how often it is right

options:
  --lexicon <path>   the lexicon to load. Without it: $KUNCHAI_LEXICON, then
                     kunchai/lexicon.bin under $XDG_DATA_HOME (or ~/.local/share) and each
                     of $XDG_DATA_DIRS, then data/lexicon.bin under the current directory
  --toy              use the built-in dozen-word test engine, with no lexicon
  --gate             with eval: exit 1 and print a CAUSE: line if the gates are not met
  -h, --help         print this";

/// What to do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Show the candidates for a line. The words given are joined with spaces.
    Decode {
        line: String,
    },
    Repl,
    Eval {
        gold: PathBuf,
        gate: bool,
    },
    Help,
}

/// Which engine to do it with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EngineChoice {
    /// The real engine over the lexicon the default search finds.
    Search,
    /// The real engine over this lexicon file.
    Lexicon(PathBuf),
    /// `kunchai_core::toy::ToyEngine`.
    Toy,
}

/// A parsed command line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Invocation {
    pub command: Command,
    pub engine: EngineChoice,
}

/// Reads the arguments after the program name. Options may come before or after the command;
/// `--` ends them. The error says what is wrong; it does not include the usage text.
pub fn parse(args: &[String]) -> Result<Invocation, String> {
    let mut positional: Vec<&str> = Vec::new();
    let mut lexicon: Option<PathBuf> = None;
    let mut toy = false;
    let mut gate = false;
    let mut help = false;

    let mut rest = args.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        match arg {
            "--" => positional.extend(rest.by_ref()),
            "--toy" => set_once(&mut toy, arg)?,
            "--gate" => set_once(&mut gate, arg)?,
            "-h" | "--help" => help = true,
            "--lexicon" => {
                let path = rest.next().ok_or("`--lexicon` needs a path")?;
                set_path_once(&mut lexicon, path)?;
            }
            _ => match arg.strip_prefix("--lexicon=") {
                Some(path) => set_path_once(&mut lexicon, path)?,
                None if arg.len() > 1 && arg.starts_with('-') => {
                    return Err(format!("unknown option `{arg}`"));
                }
                None => positional.push(arg),
            },
        }
    }

    let engine = match (toy, lexicon) {
        (true, Some(_)) => return Err("`--toy` and `--lexicon` cannot be used together".into()),
        (true, None) => EngineChoice::Toy,
        (false, Some(path)) => EngineChoice::Lexicon(path),
        (false, None) => EngineChoice::Search,
    };

    let command = match positional.split_first() {
        _ if help => Command::Help,
        None => return Err("no command given".into()),
        Some((&"help", _)) => Command::Help,
        Some((&"decode", [])) => return Err("`decode` needs the Latin to convert".into()),
        Some((&"decode", words)) => Command::Decode {
            line: words.join(" "),
        },
        Some((&"repl", [])) => Command::Repl,
        Some((&"repl", [extra, ..])) => {
            return Err(format!(
                "`repl` takes no arguments, found `{extra}`; it reads lines from standard input"
            ));
        }
        Some((&"eval", [gold])) => Command::Eval {
            gold: PathBuf::from(gold),
            gate,
        },
        Some((&"eval", files)) => {
            return Err(format!(
                "`eval` takes one evaluation set file, found {}",
                files.len()
            ));
        }
        Some((other, _)) => return Err(format!("unknown command `{other}`")),
    };
    if gate && !matches!(command, Command::Eval { .. } | Command::Help) {
        return Err("`--gate` only goes with `eval`".into());
    }

    Ok(Invocation { command, engine })
}

fn set_once(flag: &mut bool, name: &str) -> Result<(), String> {
    if *flag {
        return Err(format!("`{name}` given twice"));
    }
    *flag = true;
    Ok(())
}

fn set_path_once(slot: &mut Option<PathBuf>, path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("`--lexicon` needs a path".into());
    }
    if slot.replace(PathBuf::from(path)).is_some() {
        return Err("`--lexicon` given twice".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Invocation, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse(&args)
    }

    fn command(args: &[&str]) -> Command {
        parsed(args).unwrap().command
    }

    #[test]
    fn decode_joins_its_words_with_spaces() {
        assert_eq!(
            command(&["decode", "kon", "narak"]),
            Command::Decode {
                line: "kon narak".into()
            }
        );
        assert_eq!(
            command(&["decode", "kon narak"]),
            command(&["decode", "kon", "narak"])
        );
    }

    #[test]
    fn options_go_before_or_after_the_command() {
        let before = parsed(&["--toy", "decode", "kon"]).unwrap();
        let after = parsed(&["decode", "kon", "--toy"]).unwrap();
        assert_eq!(before, after);
        assert_eq!(before.engine, EngineChoice::Toy);

        for args in [
            &["eval", "--lexicon", "a.bin", "gold.tsv", "--gate"][..],
            &["--lexicon=a.bin", "--gate", "eval", "gold.tsv"][..],
        ] {
            assert_eq!(
                parsed(args).unwrap(),
                Invocation {
                    command: Command::Eval {
                        gold: "gold.tsv".into(),
                        gate: true
                    },
                    engine: EngineChoice::Lexicon("a.bin".into()),
                }
            );
        }
    }

    #[test]
    fn with_no_engine_option_the_lexicon_is_searched_for() {
        let invocation = parsed(&["repl"]).unwrap();
        assert_eq!(invocation.command, Command::Repl);
        assert_eq!(invocation.engine, EngineChoice::Search);
        assert_eq!(
            command(&["eval", "gold.tsv"]),
            Command::Eval {
                gold: "gold.tsv".into(),
                gate: false
            }
        );
    }

    #[test]
    fn help_wins_over_everything_else() {
        for args in [
            &["help"][..],
            &["--help"][..],
            &["-h"][..],
            &["decode", "-h"][..],
            &["nonsense", "--help"][..],
        ] {
            assert_eq!(command(args), Command::Help);
        }
    }

    #[test]
    fn a_double_dash_ends_the_options() {
        assert_eq!(
            command(&["decode", "--", "--toy"]),
            Command::Decode {
                line: "--toy".into()
            }
        );
    }

    #[test]
    fn bad_command_lines_say_what_is_wrong() {
        for (args, wanted) in [
            (&[][..], "no command"),
            (&["frobnicate"][..], "unknown command `frobnicate`"),
            (&["decode"][..], "needs the Latin"),
            (&["repl", "kon"][..], "takes no arguments"),
            (&["eval"][..], "found 0"),
            (&["eval", "a.tsv", "b.tsv"][..], "found 2"),
            (&["decode", "kon", "--json"][..], "unknown option `--json`"),
            (&["decode", "kon", "--gate"][..], "only goes with `eval`"),
            (&["repl", "--lexicon"][..], "needs a path"),
            (&["repl", "--lexicon="][..], "needs a path"),
            (&["repl", "--toy", "--toy"][..], "given twice"),
            (
                &["repl", "--lexicon", "a", "--lexicon=b"][..],
                "given twice",
            ),
            (&["repl", "--toy", "--lexicon", "a"][..], "cannot be used"),
        ] {
            let error = parsed(args).unwrap_err();
            assert!(error.contains(wanted), "{args:?}: {error}");
        }
    }
}
