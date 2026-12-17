//! The `kunchai-lexgen` command. Everything it does is in the library (`lib.rs`).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match kunchai_lexgen::run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("kunchai-lexgen: {cause}");
            ExitCode::from(2)
        }
    }
}
