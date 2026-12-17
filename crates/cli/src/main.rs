//! The `kunchai` binary: hands the process's arguments, environment and standard streams to
//! `kunchai_cli::run`.

use kunchai_cli::Streams;
use std::io::{self, IsTerminal};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let stdin = io::stdin();
    let prompt = stdin.is_terminal();
    let mut streams = Streams {
        input: &mut stdin.lock(),
        out: &mut io::stdout().lock(),
        err: &mut io::stderr().lock(),
        prompt,
    };
    ExitCode::from(kunchai_cli::run(
        &args,
        &|name| std::env::var(name).ok(),
        &mut streams,
    ))
}
