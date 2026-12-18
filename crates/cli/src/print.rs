//! What the commands print.

use crate::chunks::{Chunk, joined};
use crate::eval::{
    CompletionMeasure, Gates, MUST_FIRST_PERCENT, MUST_TOP3_PERCENT, Report, Tally, ToneMeasure,
};
use crate::gold::{GateClass, Kind};
use kunchai_core::convert::{Candidate, MAX_BUFFER};
use kunchai_core::decode::Explanation;
use kunchai_core::engine::Engine;
use std::io::{self, Write};

/// Prints, for each piece of a converted line, its full readings with their costs and its
/// prefix readings, then the converted line on a line of its own.
pub fn decode(chunks: &[Chunk], out: &mut dyn Write) -> io::Result<()> {
    for chunk in chunks.iter().filter(|chunk| !chunk.latin.is_empty()) {
        let Some(left) = &chunk.left else {
            writeln!(
                out,
                "{}  (not given to the engine: more than {MAX_BUFFER} characters, or something other than letters, apostrophes and a tone digit 0 to 4 right after a letter)",
                chunk.latin
            )?;
            writeln!(out, "  kept as typed")?;
            continue;
        };
        let context = match (&left.last_word, left.at_start) {
            (Some(word), _) => format!("after {word}"),
            (None, true) => "at the start of a sentence".to_string(),
            (None, false) => "left context unknown".to_string(),
        };
        writeln!(out, "{}  ({context})", chunk.latin)?;

        if chunk.conversion.full.is_empty() {
            writeln!(out, "  no full reading: kept as typed")?;
        }
        for (rank, candidate) in chunk.conversion.full.iter().enumerate() {
            writeln!(
                out,
                "  full   {:>2}  {}  cost {:.2}  {}",
                rank + 1,
                candidate.text,
                candidate.cost,
                spans(candidate, &chunk.latin)
            )?;
        }
        for (rank, candidate) in chunk.conversion.completions.iter().enumerate() {
            let settled = if rank == 0 && chunk.conversion.completion_first {
                "  (picked twice: shown first)"
            } else {
                ""
            };
            writeln!(
                out,
                "  complete {:>2}  {}  cost {:.2}  {}{settled}",
                rank + 1,
                candidate.text,
                candidate.cost,
                spans(candidate, &chunk.latin)
            )?;
        }
        for candidate in &chunk.conversion.prefix {
            writeln!(
                out,
                "  prefix     {}  cost {:.2}  {}",
                candidate.text,
                candidate.cost,
                spans(candidate, &chunk.latin)
            )?;
        }
    }
    writeln!(out, "{}", joined(chunks))
}

/// Each word of a candidate with the letters it was read from: `krai=ใคร kin=กิน`.
fn spans(candidate: &Candidate, latin: &str) -> String {
    candidate
        .words
        .iter()
        .map(|word| {
            let letters = latin.get(word.latin.clone()).unwrap_or("?");
            format!("{letters}={}", word.text)
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Prints an evaluation run: the counts per gate class, per kind and overall, where the
/// gates stand, and every case whose expected text was not first with what came first.
pub fn report(
    heading: &str,
    report: &Report,
    gates: &Gates,
    out: &mut dyn Write,
) -> io::Result<()> {
    writeln!(out, "{heading}")?;
    writeln!(out)?;
    writeln!(
        out,
        "{:<16}{:>6}  {:>14}  {:>14}",
        "", "cases", "first", "top 3"
    )?;
    for class in GateClass::ALL {
        row(&format!("class {}", class.tag()), report.class(class), out)?;
    }
    for kind in Kind::ALL {
        row(&format!("kind {}", kind.tag()), report.kind(kind), out)?;
    }
    row("all", report.all(), out)?;

    writeln!(out)?;
    writeln!(out, "gates")?;
    let apart = match gates.user_excused.len() {
        0 => String::new(),
        excused => format!(" but the {excused} listed as not met yet"),
    };
    writeln!(
        out,
        "  user first   {} of {}, needs every one{apart}: {}",
        gates.user.first,
        gates.user.cases,
        verdict(gates.user_met())
    )?;
    writeln!(
        out,
        "  must first   {} of {} ({}), needs {MUST_FIRST_PERCENT}%: {}",
        gates.must.first,
        gates.must.cases,
        shown(gates.must.first_percent()),
        verdict(gates.must_first_met())
    )?;
    writeln!(
        out,
        "  must top 3   {} of {} ({}), needs {MUST_TOP3_PERCENT}%: {}",
        gates.must.top3,
        gates.must.cases,
        shown(gates.must.top3_percent()),
        verdict(gates.must_top3_met())
    )?;

    let failures: Vec<_> = report.failures().collect();
    writeln!(out)?;
    if failures.is_empty() {
        return writeln!(out, "every case was first");
    }
    writeln!(
        out,
        "not first: {} of {} cases (line, tags, typed, expected, got)",
        failures.len(),
        report.outcomes.len()
    )?;
    for outcome in failures {
        writeln!(
            out,
            "  {}\t{},{}\t{}\t{}\t{}{}",
            outcome.case.line,
            outcome.case.class.tag(),
            outcome.case.kind.tag(),
            outcome.case.latin,
            outcome.case.thai,
            outcome.got,
            if outcome.top3 {
                "\t(in the first 3)"
            } else {
                ""
            }
        )?;
    }
    Ok(())
}

/// Prints the completion measure: for each cut, where the expected text stands among the
/// rows with completions and without, then the cases completions push out of the first
/// three rows.
pub fn completions(measure: &CompletionMeasure, out: &mut dyn Write) -> io::Result<()> {
    writeln!(out)?;
    writeln!(
        out,
        "completions: one-piece cases that are first, typed short (rows as a session shows them)"
    )?;
    writeln!(
        out,
        "{:<26}{:>6}  {:>14}  {:>14}  {:>14}",
        "", "cases", "first row", "first 3 rows", "first page"
    )?;
    for (cut, (with, without)) in (1..).zip(&measure.cut) {
        for (name, tally) in [("with completions", with), ("without", without)] {
            let percent = |part: usize| shown(percent_of(part, tally.cases));
            writeln!(
                out,
                "{:<26}{:>6}  {:>6} {:>7}  {:>6} {:>7}  {:>6} {:>7}",
                format!("{cut} short, {name}"),
                tally.cases,
                tally.first,
                percent(tally.first),
                tally.top3,
                percent(tally.top3),
                tally.page,
                percent(tally.page)
            )?;
        }
    }
    writeln!(
        out,
        "in the first 3 rows without completions and not with them: {}",
        measure.lost.len()
    )?;
    for case in &measure.lost {
        writeln!(out, "  {}\t{}\t{}", case.line, case.latin, case.thai)?;
    }
    writeln!(
        out,
        "readings that spell every letter, moved down by completions:"
    )?;
    for (name, pushed) in [
        ("gold pieces typed in full", &measure.pushed_gold),
        ("every 2- and 3-letter buffer", &measure.pushed_short),
    ] {
        writeln!(
            out,
            "  {name} ({} buffers): {} of {} out of the first 3 rows, {} of {} off the first page, {} past the second",
            pushed.buffers,
            pushed.out_of_top3,
            pushed.top3,
            pushed.off_page,
            pushed.page,
            pushed.past_page_two
        )?;
    }
    Ok(())
}

/// Prints the tone measure: where the expected text stands among the rows without digits,
/// with every tone typed, with the last only and with one wrong; what the digits gain; the
/// cases left out; and the cases the digits move down.
pub fn tones(measure: &ToneMeasure, out: &mut dyn Write) -> io::Result<()> {
    writeln!(out)?;
    writeln!(
        out,
        "tones: one-piece cases typed with tone digits (rows as a session shows them)"
    )?;
    writeln!(
        out,
        "{:<26}{:>6}  {:>14}  {:>14}  {:>14}",
        "", "tries", "first row", "first 3 rows", "first page"
    )?;
    for (name, tally) in [
        ("without digits", &measure.plain),
        ("every tone typed", &measure.every),
        ("last tone only", &measure.last),
        ("one tone wrong", &measure.one_wrong),
        ("shared final, no digits", &measure.shared_plain),
        ("shared final, every tone", &measure.shared_every),
    ] {
        let percent = |part: usize| shown(percent_of(part, tally.cases));
        writeln!(
            out,
            "{:<26}{:>6}  {:>6} {:>7}  {:>6} {:>7}  {:>6} {:>7}",
            name,
            tally.cases,
            tally.first,
            percent(tally.first),
            tally.top3,
            percent(tally.top3),
            tally.page,
            percent(tally.page)
        )?;
    }
    let gain = |with: usize, without: usize| with as i64 - without as i64;
    for (name, tally) in [
        ("every tone typed", &measure.every),
        ("the last tone only", &measure.last),
    ] {
        writeln!(
            out,
            "{name} against no digits: first row {:+} cases, first 3 rows {:+}, first page {:+}",
            gain(tally.first, measure.plain.first),
            gain(tally.top3, measure.plain.top3),
            gain(tally.page, measure.plain.page)
        )?;
    }
    writeln!(
        out,
        "one tone wrong is tried once for each syllable of each case, that syllable given another tone"
    )?;
    writeln!(
        out,
        "shared final: the cases whose letters share a final consonant between two syllables, kept apart; the digit goes after the first syllable's own letters, and the consonant after it closes that syllable too"
    )?;
    writeln!(
        out,
        "not measured: {} cases of several pieces, {} the letters do not spell, {} too long with digits",
        measure.several_pieces, measure.unread, measure.too_long
    )?;
    let place = |row: Option<usize>| match row {
        Some(row) => format!("row {}", row + 1),
        None => "not in the rows".to_string(),
    };
    let lists = [
        (
            "lower in the rows with every tone typed than without",
            &measure.worse,
        ),
        (
            "shared final, every tone typed, against no digits",
            &measure.shared,
        ),
    ];
    for (name, list) in lists {
        writeln!(out, "{name}: {}", list.len())?;
        list_rows(list, &place, out)?;
    }
    Ok(())
}

/// One line for each case: its line, Latin, Latin with digits, text, and its rows.
fn list_rows(
    list: &[crate::eval::Worse],
    place: &dyn Fn(Option<usize>) -> String,
    out: &mut dyn Write,
) -> io::Result<()> {
    for worse in list {
        writeln!(
            out,
            "  {}\t{}\t{}\t{}\t{} -> {}",
            worse.case.line,
            worse.case.latin,
            worse.typed,
            worse.case.thai,
            place(worse.plain),
            place(worse.toned)
        )?;
    }
    Ok(())
}

fn percent_of(part: usize, whole: usize) -> Option<f64> {
    (whole > 0).then(|| part as f64 * 100.0 / whole as f64)
}

fn row(name: &str, tally: Tally, out: &mut dyn Write) -> io::Result<()> {
    writeln!(
        out,
        "{name:<16}{:>6}  {:>6} {:>7}  {:>6} {:>7}",
        tally.cases,
        tally.first,
        shown(tally.first_percent()),
        tally.top3,
        shown(tally.top3_percent())
    )
}

fn shown(percent: Option<f64>) -> String {
    match percent {
        Some(percent) => format!("{percent:.1}%"),
        None => "-".to_string(),
    }
}

fn verdict(met: bool) -> &'static str {
    if met { "met" } else { "NOT MET" }
}

/// Prints, for each piece of `latin`, the cost of the engine's best reading taken apart word
/// by word, and when `thai` is given the cheapest way to spell its piece in the same place,
/// so that what the expected text lost by can be read off.
pub fn explain(
    engine: &Engine,
    latin: &str,
    thai: Option<&str>,
    out: &mut dyn Write,
) -> io::Result<()> {
    let chunks = crate::chunks::convert_line(engine, latin);
    let wanted: Vec<Option<&str>> = match thai {
        Some(thai) => thai.split(' ').map(Some).collect(),
        None => Vec::new(),
    };
    for (at, chunk) in chunks.iter().enumerate() {
        let Some(left) = &chunk.left else {
            continue;
        };
        writeln!(out, "{}", chunk.latin)?;
        explained(out, "best", engine.explain(&chunk.latin, left))?;
        if let Some(Some(want)) = wanted.get(at) {
            explained(out, "wanted", engine.explain_text(&chunk.latin, left, want))?;
        }
    }
    Ok(())
}

fn explained(out: &mut dyn Write, label: &str, found: Option<Explanation>) -> io::Result<()> {
    let Some(found) = found else {
        return writeln!(out, "  {label}: the buffer cannot spell it");
    };
    writeln!(
        out,
        "  {label} {}  total {:.2}  end {:.2}",
        found.text, found.total, found.end
    )?;
    for word in &found.words {
        // Each syllable with the digit of the tone the reading says it with.
        let reading: Vec<String> = (word.reading.iter().zip(&word.tones))
            .map(|(syl, tone)| format!("{syl}{}", tone.id()))
            .collect();
        writeln!(
            out,
            "    {:<12} {:<14} count {:.2}{}  spelling {:.2}  penalty {:.2}  word {:.2}{}{}",
            word.text,
            reading.join("."),
            word.count,
            if word.pair_seen { " (pair)" } else { "       " },
            word.spelling,
            word.penalty,
            word.word,
            if word.tone > 0.0 {
                format!("  tone {:.2}", word.tone)
            } else {
                String::new()
            },
            if word.memory > 0.0 {
                format!("  memory -{:.2}", word.memory)
            } else {
                String::new()
            }
        )?;
    }
    Ok(())
}
