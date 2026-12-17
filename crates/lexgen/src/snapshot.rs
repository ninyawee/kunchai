//! `snapshot <source>`: reads upstream files from `data/raw/` and writes TSVs under
//! `data/sources/`. Each source is its own module.

mod tnc;
mod vistec;
mod volubilis;
mod wiktionary;
mod words;

pub fn run(args: &[String]) -> Result<(), String> {
    let Some((source, rest)) = args.split_first() else {
        return Err(format!("`snapshot` needs a source\n{}", crate::usage()));
    };
    match source.as_str() {
        "wiktionary" => wiktionary::run(rest),
        "words" => words::run(rest),
        "tnc" => tnc::run(rest),
        "vistec" => vistec::run(rest),
        "volubilis" => volubilis::run(rest),
        other => Err(format!(
            "unknown snapshot source `{other}`\n{}",
            crate::usage()
        )),
    }
}
