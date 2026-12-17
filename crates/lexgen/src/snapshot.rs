//! `snapshot <source>`: reads upstream files from `data/raw/` and writes one TSV under
//! `data/sources/`. Each source is its own module.

mod wiktionary;

pub fn run(args: &[String]) -> Result<(), String> {
    let Some((source, rest)) = args.split_first() else {
        return Err(format!("`snapshot` needs a source\n{}", crate::usage()));
    };
    match source.as_str() {
        "wiktionary" => wiktionary::run(rest),
        other => Err(format!(
            "{}; the only snapshot built so far is `wiktionary`",
            crate::not_built(&format!("snapshot {other}"))
        )),
    }
}
