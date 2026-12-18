//! The `build` command: makes `data/lexicon.bin` from the snapshots in `data/sources/`, with
//! the readers of `kunchai_core::thai` and the writer `kunchai_core::lexicon::LexiconBuilder`,
//! then prints a report. The rules themselves are in `pipeline`.

pub mod pipeline;
mod sources;

pub use sources::EXTRA_HEADER;

use crate::args::Flags;
use crate::tsv;
use kunchai_core::lexicon::{LexiconBuilder, WordId};
use kunchai_core::phon::TonedReading;
use kunchai_core::thai;
use pipeline::{Readers, Report, Settings, Sink};
use std::panic::{self, AssertUnwindSafe};

impl Sink for LexiconBuilder {
    fn add_word(
        &mut self,
        thai: &str,
        formal: u32,
        casual: u32,
        readings: &[TonedReading],
    ) -> Option<WordId> {
        LexiconBuilder::add_word(self, thai, formal, casual, readings)
    }

    fn add_bigram(&mut self, prev: Option<WordId>, next: Option<WordId>, formal: u32, casual: u32) {
        LexiconBuilder::add_bigram(self, prev, next, formal, casual);
    }

    fn set_totals(&mut self, formal: u64, casual: u64) {
        LexiconBuilder::set_totals(self, formal, casual);
    }

    fn set_sentences(&mut self, formal: u64, casual: u64) {
        LexiconBuilder::set_sentences(self, formal, casual);
    }
}

/// The core's readers.
pub const CORE_READERS: Readers = Readers {
    parse_ipa: thai::parse_ipa,
    read_respelling: thai::read_respelling,
    g2p: thai::g2p,
    ipa_tones: thai::parse_ipa_toned,
    respelling_tones: thai::read_respelling_toned,
    g2p_tones: thai::g2p_toned,
};

/// Fails, naming the reader, if one of `readers` cannot read คน, which every reader must.
/// This catches a core whose readers are not written yet, before an empty lexicon is built.
pub fn check_readers(readers: &Readers) -> Result<(), String> {
    let mut missing = Vec::new();
    if (readers.parse_ipa)("/kʰon˧/").is_none_or(|s| s.is_empty()) {
        missing.push("kunchai_core::thai::parse_ipa cannot read `/kʰon˧/`");
    }
    if (readers.read_respelling)("คน").is_none_or(|s| s.is_empty()) {
        missing.push("kunchai_core::thai::read_respelling cannot read `คน`");
    }
    if (readers.g2p)("คน", 1).is_empty() {
        missing.push("kunchai_core::thai::g2p gives no reading for `คน`");
    }
    let toned = |tones: Option<Vec<Option<kunchai_core::phon::Tone>>>| {
        tones.is_some_and(|tones| !tones.is_empty() && tones.iter().all(Option::is_some))
    };
    let tones = |read: Vec<(_, Option<_>)>| read.into_iter().map(|(_, tone)| tone).collect();
    if !toned((readers.ipa_tones)("/kʰon˧/").map(tones)) {
        missing.push("kunchai_core::thai::parse_ipa_toned gives no tone for `/kʰon˧/`");
    }
    if (readers.respelling_tones)("คน").is_none_or(|s| s.is_empty()) {
        missing.push("kunchai_core::thai::read_respelling_toned cannot read `คน`");
    }
    if (readers.g2p_tones)("คน", 1).is_empty() {
        missing.push("kunchai_core::thai::g2p_toned gives no reading for `คน`");
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{}.\nThe core's Thai readers are not built yet in this checkout (docs/spec.md, \"Thai spelling to sound\"); the lexicon cannot be built without them.",
            missing.join("; ")
        ))
    }
}

/// Runs `f`, turning a panic into an error that quotes the panic message, without printing a
/// backtrace.
pub fn without_panics<T>(what: &str, f: impl FnOnce() -> T) -> Result<T, String> {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(previous);
    result.map_err(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "no message".to_string());
        format!("{what} panicked: {message}")
    })
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(
        args,
        &[
            "--sources",
            "--out",
            "--min-formal-pair",
            "--min-casual-pair",
        ],
    )?;
    let defaults = Settings::default();
    let settings = Settings {
        min_formal_pair: flags.number("--min-formal-pair", defaults.min_formal_pair)?,
        min_casual_pair: flags.number("--min-casual-pair", defaults.min_casual_pair)?,
        ..defaults
    };
    let dir = flags.or("--sources", "data/sources");
    let out = flags.or("--out", "data/lexicon.bin");
    let (report, size) = write_lexicon(dir, out, &settings)?;
    print!("{}", report.render(size));
    println!("wrote {out}");
    Ok(())
}

/// Builds the lexicon from the snapshots in the directory `sources` (normally
/// `data/sources`) and returns what the build did and the bytes of `lexicon.bin`. The same
/// snapshots and settings give the same bytes.
pub fn build_lexicon(sources: &str, settings: &Settings) -> Result<(Report, Vec<u8>), String> {
    let sources = sources::parse(&sources::Texts::read(sources)?)?;
    check_readers(&CORE_READERS)?;
    without_panics("kunchai_core::lexicon::LexiconBuilder", || {
        let mut builder = LexiconBuilder::new();
        let report = pipeline::run(&sources, &CORE_READERS, settings, &mut builder)?;
        Ok::<_, String>((report, builder.build()))
    })
    .map_err(|e| {
        format!("{e}\nThe core's lexicon writer is not built yet in this checkout, or failed (docs/spec.md, \"Lexicon\").")
    })?
}

/// [`build_lexicon`], then writes the bytes to the file `out`. Returns the report and the
/// number of bytes written.
pub fn write_lexicon(
    sources: &str,
    out: &str,
    settings: &Settings,
) -> Result<(Report, usize), String> {
    let (report, bytes) = build_lexicon(sources, settings)?;
    tsv::write(out, &bytes)?;
    Ok((report, bytes.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kunchai_core::phon::{Reading, Syl};

    fn none(_: &str) -> Option<Vec<Syl>> {
        None
    }
    fn nothing(_: &str, _: usize) -> Vec<Reading> {
        Vec::new()
    }

    #[test]
    fn missing_readers_are_named() {
        let stubs = Readers {
            parse_ipa: none,
            read_respelling: none,
            g2p: nothing,
            ipa_tones: |_| None,
            respelling_tones: |_| None,
            g2p_tones: |_, _| Vec::new(),
        };
        let err = check_readers(&stubs).unwrap_err();
        assert!(err.contains("parse_ipa"));
        assert!(err.contains("read_respelling"));
        assert!(err.contains("g2p"));
        assert!(err.contains("parse_ipa_toned"));
        assert!(err.contains("read_respelling_toned"));
        assert!(err.contains("g2p_toned"));
    }

    fn respelled(word: &str, respelling: &str) -> bool {
        let letters = pipeline::Letters::new(&CORE_READERS);
        let syls = thai::read_respelling(respelling).expect("a respelling");
        letters.fits_word(word, &syls, &thai::g2p(word, 8))
    }

    #[test]
    fn respellings_that_cannot_be_the_words_are_refused() {
        // Cut short, or another entry's, or a typo (Volubilis rows the build used before).
        assert!(!respelled("การกุศล", "กุ-สน"));
        assert!(!respelled("ธาตุแท้", "ทาด"));
        assert!(!respelled("เหลวแหลก", "เหฺลว"));
        assert!(!respelled("อันที่จริง", "อัน-อัน-จิง"));
        assert!(!respelled("ดั้งจมูก", "จะ-หฺมูก"));
        assert!(!respelled("ฆ่าเชื้อ", "น้ำ-ยา-ค่า-เชื้อ"));
        assert!(!respelled("วันมาฆบูชา", "มา-คะ"));
        // The last syllable's final consonant cut off, or cut short once an added ปะ is set
        // aside.
        assert!(!respelled("เพชรตาแมว", "เพ็ด-ตา-แม"));
        assert!(!respelled("ปลาตะเพียน", "ปฺลา-ตะ-เพีย"));
        assert!(!respelled("รถโรงเรียน", "รด-โรง-เรีย"));
        assert!(!respelled("อัปยศอดสู", "อับ-ปะ-ยด"));
        // Irregular but right: kept.
        assert!(respelled("ปรสิตวิทยา", "ปะ-ระ-สิด-ตะ-วิด-ทะ-ยา"));
        assert!(respelled("ทรมาทรกรรม", "ทอ-ระ-มา-ทอ-ระ-กำ"));
        assert!(respelled("ถัทธ", "ถัด"));
        assert!(respelled("อวิชชา", "อะ-วิด-ชา"));
        assert!(respelled("ทราย", "ซาย"));
        assert!(respelled("ปรนัย", "ปอ-ระ-ไน"));
        assert!(respelled("อนาคต", "อะ-นา-คด"));
        assert!(respelled("ปลาตะเพียน", "ปฺลา-ตะ-เพียน"));
        assert!(respelled("กะโหลกศีรษะ", "กะ-โหฺลก-สี-สะ"));
        assert!(respelled("ธรรมจรณะ", "ทำ-มะ-จะ-ระ-นะ"));
        assert!(respelled("สรุสระ", "สะ-หฺรุ-สะ-หฺระ"));
    }

    #[test]
    fn letter_names_are_recognised() {
        let letters = pipeline::Letters::new(&CORE_READERS);
        let ipa = |text: &str| thai::parse_ipa(text).expect("IPA");
        assert!(letters.spells_names("พบ", &ipa("/pʰɔː˧.bɔː˧/")));
        assert!(letters.spells_names("กทม", &ipa("/kɔː˧.tʰɔː˧.mɔː˧/")));
        assert!(!letters.spells_names("พบ", &ipa("/pʰop̚˦˥/")));
        assert!(!letters.spells_names("พอ", &ipa("/pʰɔː˧/")));
    }

    #[test]
    fn a_panic_becomes_an_error() {
        let err = without_panics("the writer", || -> u32 { panic!("not implemented") });
        assert_eq!(err, Err("the writer panicked: not implemented".to_string()));
        assert_eq!(without_panics("the writer", || 7), Ok(7));
    }
}
