//! Running the evaluation set through an engine, and the gates on the result
//! (docs/spec.md, "Evaluation").

use crate::chunks::{convert_line, is_buffer, joined};
use crate::gold::{self, Case, GateClass, Kind};
use kunchai_core::convert::{Conversion, Convert, LeftContext, MAX_BUFFER};
use kunchai_core::engine::Engine;
use kunchai_core::phon::Tone;
use kunchai_core::session::{self, PAGE_SIZE};
use std::path::Path;

/// `must` cases have to be the first candidate at least this often, in percent.
pub const MUST_FIRST_PERCENT: usize = 85;

/// `must` cases have to be among the first three candidates at least this often, in percent.
pub const MUST_TOP3_PERCENT: usize = 95;

/// How many candidates "in the first three" looks at.
const TOP: usize = 3;

/// What an engine did with one case.
#[derive(Clone, PartialEq, Debug)]
pub struct Outcome {
    pub case: Case,
    /// The converted line: each piece's first full reading, or the piece as typed.
    pub got: String,
    /// The expected text is the first full reading of every piece.
    pub first: bool,
    /// The expected text is among the first three full readings of every piece.
    pub top3: bool,
}

/// A count of cases and how many of them passed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tally {
    pub cases: usize,
    pub first: usize,
    pub top3: usize,
}

impl Tally {
    /// Percent of cases where the expected text was first. `None` when there are no cases.
    pub fn first_percent(&self) -> Option<f64> {
        percent(self.first, self.cases)
    }

    /// Percent of cases where the expected text was in the first three. `None` when there
    /// are no cases.
    pub fn top3_percent(&self) -> Option<f64> {
        percent(self.top3, self.cases)
    }
}

fn percent(part: usize, whole: usize) -> Option<f64> {
    (whole > 0).then(|| part as f64 * 100.0 / whole as f64)
}

/// The outcome of every case, in file order.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
}

impl Report {
    /// Counts the cases `wanted` picks.
    pub fn tally(&self, wanted: impl Fn(&Case) -> bool) -> Tally {
        let mut tally = Tally::default();
        for outcome in self.outcomes.iter().filter(|o| wanted(&o.case)) {
            tally.cases += 1;
            tally.first += usize::from(outcome.first);
            tally.top3 += usize::from(outcome.top3);
        }
        tally
    }

    pub fn class(&self, class: GateClass) -> Tally {
        self.tally(|case| case.class == class)
    }

    pub fn kind(&self, kind: Kind) -> Tally {
        self.tally(|case| case.kind == kind)
    }

    pub fn all(&self) -> Tally {
        self.tally(|_| true)
    }

    /// The cases whose expected text was not first, in file order.
    pub fn failures(&self) -> impl Iterator<Item = &Outcome> {
        self.outcomes.iter().filter(|outcome| !outcome.first)
    }
}

/// Converts every case's Latin the way `decode` would and compares with the expected text,
/// piece by piece. A line of several pieces passes only if every piece does.
pub fn run(engine: &dyn Convert, cases: &[Case]) -> Report {
    let outcomes = cases
        .iter()
        .map(|case| {
            let chunks = convert_line(engine, &case.latin);
            let expected: Vec<&str> = case.thai.split(' ').collect();
            let mut first = chunks.len() == expected.len();
            let mut top3 = first;
            for (chunk, want) in chunks.iter().zip(&expected) {
                let rank = chunk
                    .conversion
                    .full
                    .iter()
                    .position(|candidate| candidate.text == *want);
                first &= rank == Some(0);
                top3 &= rank.is_some_and(|rank| rank < TOP);
            }
            Outcome {
                case: case.clone(),
                got: joined(&chunks),
                first,
                top3,
            }
        })
        .collect();
    Report { outcomes }
}

/// Where a text stands among the rows a session shows: first, in the first three, on the
/// first page. Counted over cases.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RowTally {
    pub cases: usize,
    pub first: usize,
    pub top3: usize,
    pub page: usize,
}

impl RowTally {
    fn add(&mut self, at: Option<usize>) {
        self.cases += 1;
        self.first += usize::from(at == Some(0));
        self.top3 += usize::from(at.is_some_and(|at| at < TOP));
        self.page += usize::from(at.is_some_and(|at| at < PAGE_SIZE));
    }
}

/// How completions do on the evaluation set (docs/spec.md, "Evaluation").
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CompletionMeasure {
    /// For the cut of one letter, two and three: every one-piece case whose expected text is
    /// the first reading of its whole Latin, typed that many letters short (when at least
    /// [`CUT_LEAVES`] letters are left), and where its text then stands among the rows: as
    /// shown with completions, and as the same rows would be without them.
    pub cut: [(RowTally, RowTally); CUTS],
    /// The cases whose expected text is in the first three rows without completions, piece
    /// by piece, and not with them.
    pub lost: Vec<Case>,
    /// The readings that spell every letter, over every piece of every case typed in full,
    /// that completions move down the rows.
    pub pushed_gold: Pushed,
    /// The same over every buffer of two and of three letters, a to z, with no word before.
    pub pushed_short: Pushed,
}

/// How many letters the completion measure cuts off, one to this many.
pub const CUTS: usize = 3;

/// Readings that spell every letter (`full`) and where completions put them: of those in the
/// first three rows without completions, how many are not with them; the same for the first
/// page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Pushed {
    pub buffers: usize,
    pub top3: usize,
    pub out_of_top3: usize,
    pub page: usize,
    pub off_page: usize,
    /// Of those on the first page without completions, how many are past the second with them.
    pub past_page_two: usize,
}

impl Pushed {
    fn add(&mut self, latin: &str, conversion: &Conversion) {
        self.buffers += 1;
        for reading in &conversion.full {
            let without = row_of(latin, conversion, false, &reading.text);
            let with = row_of(latin, conversion, true, &reading.text);
            let below = |at: Option<usize>, rows: usize| at.is_none_or(|at| at >= rows);
            if !below(without, TOP) {
                self.top3 += 1;
                self.out_of_top3 += usize::from(below(with, TOP));
            }
            if !below(without, PAGE_SIZE) {
                self.page += 1;
                self.off_page += usize::from(below(with, PAGE_SIZE));
                self.past_page_two += usize::from(below(with, 2 * PAGE_SIZE));
            }
        }
    }
}

/// The fewest letters a cut case keeps.
pub const CUT_LEAVES: usize = 3;

/// Where `want` stands among the rows a session shows for a conversion of `latin`
/// (`session::rows`, the raw Latin row counted), with or without its completions.
fn row_of(latin: &str, conversion: &Conversion, completions: bool, want: &str) -> Option<usize> {
    let mut conversion = conversion.clone();
    if !completions {
        conversion.completions.clear();
        conversion.completion_first = false;
    }
    let (rows, _) = session::rows(latin, conversion);
    rows.iter()
        .position(|row| !row.words.is_empty() && row.text == want)
}

/// `latin` with its last `cut` letters taken off, and any apostrophe left at its end; `None`
/// when fewer than [`CUT_LEAVES`] letters would be left.
fn cut_short(latin: &str, cut: usize) -> Option<String> {
    let letters = latin.bytes().filter(u8::is_ascii_alphabetic).count();
    if letters < cut + CUT_LEAVES {
        return None;
    }
    let mut short = latin.to_string();
    let mut taken = 0;
    while taken < cut {
        if short.pop()?.is_ascii_alphabetic() {
            taken += 1;
        }
    }
    Some(short.trim_end_matches('\'').to_string())
}

/// Measures completions on `cases`: see [`CompletionMeasure`].
pub fn measure_completions(engine: &dyn Convert, cases: &[Case]) -> CompletionMeasure {
    let mut measure = CompletionMeasure::default();
    for case in cases {
        let chunks = convert_line(engine, &case.latin);
        let expected: Vec<&str> = case.thai.split(' ').collect();
        if chunks.len() == expected.len() {
            let in_top = |completions: bool| {
                chunks.iter().zip(&expected).all(|(chunk, want)| {
                    row_of(&chunk.latin, &chunk.conversion, completions, want)
                        .is_some_and(|at| at < TOP)
                })
            };
            if in_top(false) && !in_top(true) {
                measure.lost.push(case.clone());
            }
        }
        for chunk in &chunks {
            measure.pushed_gold.add(&chunk.latin, &chunk.conversion);
        }
        let [chunk] = &chunks[..] else {
            continue;
        };
        let first = chunk.conversion.full.first();
        if expected.len() != 1 || first.is_none_or(|first| first.text != case.thai) {
            continue;
        }
        for (at, cut) in (1..=CUTS).enumerate() {
            let Some(short) = cut_short(&case.latin, cut) else {
                continue;
            };
            let conversion = engine.convert(&short, &LeftContext::default());
            let (with, without) = &mut measure.cut[at];
            with.add(row_of(&short, &conversion, true, &case.thai));
            without.add(row_of(&short, &conversion, false, &case.thai));
        }
    }
    let letters = || (b'a'..=b'z').map(char::from);
    let short = (letters().flat_map(|a| letters().map(move |b| [a, b].iter().collect()))).chain(
        letters().flat_map(|a| {
            letters().flat_map(move |b| letters().map(move |c| [a, b, c].iter().collect()))
        }),
    );
    for latin in short {
        let latin: String = latin;
        let conversion = engine.convert(&latin, &LeftContext::default());
        measure.pushed_short.add(&latin, &conversion);
    }
    measure
}

/// How typed tones do on the evaluation set (docs/spec.md, "Evaluation"): every case of one
/// piece, typed with tone digits, and where its expected text then stands among the rows.
/// The tone of each syllable, and where it ends, are the ones of the engine's own reading of
/// the expected text from the case's letters (`tone_places`), so this measures what the
/// digits do to the ranking, not whether the lexicon's tones are right.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ToneMeasure {
    /// The measured cases as the set has them, without digits.
    pub plain: RowTally,
    /// The same cases with the right digit after every syllable.
    pub every: RowTally,
    /// With the right digit after the last syllable only.
    pub last: RowTally,
    /// With a digit after every syllable and one of them wrong: each case is counted once
    /// for each of its syllables, that syllable given another tone.
    pub one_wrong: RowTally,
    /// Cases not measured: of several pieces.
    pub several_pieces: usize,
    /// Apart from the measured cases: those whose letters share a final consonant between two
    /// syllables (`sawadee`, สวัส-ดี), with the digit typed where the first syllable's own
    /// letters end, before the shared consonant (`sa1wa1dee0`), which then closes that
    /// syllable too. Without digits, then with every tone typed there.
    pub shared_plain: RowTally,
    pub shared_every: RowTally,
    /// Those cases, each with what was typed and the rows of its expected text.
    pub shared: Vec<Worse>,
    /// Not measured: the letters do not spell the expected text at all.
    pub unread: usize,
    /// Not measured: with its digits the case is longer than a buffer.
    pub too_long: usize,
    /// The measured cases whose expected text stands lower in the rows with every tone typed
    /// than without.
    pub worse: Vec<Worse>,
}

/// A case that typed tones made worse: what was typed, and the row of the expected text
/// without digits and with them (`None`: not in the rows).
#[derive(Clone, PartialEq, Debug)]
pub struct Worse {
    pub case: Case,
    pub typed: String,
    pub plain: Option<usize>,
    pub toned: Option<usize>,
}

/// Why a buffer cannot be typed with the tones of a text: its letters do not spell it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unread;

/// Where the tone digits of a text go in a buffer: see [`tone_places`].
#[derive(Clone, PartialEq, Debug)]
pub struct TonePlaces {
    /// For each syllable, in order: the byte where its digit is typed, and its tone.
    pub places: Vec<(usize, Tone)>,
    /// True when a syllable shares its final consonant with the next: its digit is then
    /// before that consonant, which closes the syllable across the digit.
    pub shared: bool,
}

/// Where the tone digits of `thai` go in `latin`, one buffer with no digits, and which they
/// are: for each syllable of the cheapest way the letters spell `thai`, the byte one past its
/// own last letter and its tone, in order.
pub fn tone_places(engine: &Engine, latin: &str, thai: &str) -> Result<TonePlaces, Unread> {
    let read = engine
        .explain_text(latin, &LeftContext::default(), thai)
        .ok_or(Unread)?;
    let mut found = TonePlaces {
        places: Vec::new(),
        shared: false,
    };
    for word in &read.words {
        if word.syllable_ends.len() != word.tones.len() {
            return Err(Unread);
        }
        found.shared |= word.shares_consonant;
        found.places.extend(
            word.syllable_ends
                .iter()
                .copied()
                .zip(word.tones.iter().copied()),
        );
    }
    Ok(found)
}

/// `latin` with a tone digit put in at each of `places`, which are in ascending order.
pub fn with_digits(latin: &str, places: &[(usize, Tone)]) -> String {
    let mut typed = String::with_capacity(latin.len() + places.len());
    let mut from = 0;
    for &(at, tone) in places {
        typed.push_str(&latin[from..at]);
        typed.push(char::from(b'0' + tone.id()));
        from = at;
    }
    typed.push_str(&latin[from..]);
    typed
}

/// Measures typed tones on `cases`: see [`ToneMeasure`].
pub fn measure_tones(engine: &Engine, cases: &[Case]) -> ToneMeasure {
    let mut measure = ToneMeasure::default();
    let left = LeftContext::default();
    for case in cases {
        if case.latin.contains(' ') || case.thai.contains(' ') {
            measure.several_pieces += 1;
            continue;
        }
        let found = match is_buffer(&case.latin) {
            true => tone_places(engine, &case.latin, &case.thai),
            false => Err(Unread),
        };
        let Ok(TonePlaces { places, shared }) = found else {
            measure.unread += 1;
            continue;
        };
        let every = with_digits(&case.latin, &places);
        if every.len() > MAX_BUFFER {
            measure.too_long += 1;
            continue;
        }
        let row = |typed: &str| {
            let conversion = engine.convert(typed, &left);
            row_of(typed, &conversion, true, &case.thai)
        };
        let (plain, toned) = (row(&case.latin), row(&every));
        if shared {
            measure.shared_plain.add(plain);
            measure.shared_every.add(toned);
            measure.shared.push(Worse {
                case: case.clone(),
                typed: every,
                plain,
                toned,
            });
            continue;
        }
        measure.plain.add(plain);
        measure.every.add(toned);
        let last = &places[places.len().saturating_sub(1)..];
        measure.last.add(row(&with_digits(&case.latin, last)));
        for at in 0..places.len() {
            // Another tone for this syllable: which of the four others turns with the case
            // and the syllable, so that all are tried over the set.
            let mut wrong = places.clone();
            let right = usize::from(wrong[at].1.id());
            wrong[at].1 = Tone::ALL[(right + 1 + (case.line + at) % 4) % Tone::COUNT];
            measure
                .one_wrong
                .add(row(&with_digits(&case.latin, &wrong)));
        }
        let lower = match (plain, toned) {
            (Some(plain), Some(toned)) => toned > plain,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if lower {
            measure.worse.push(Worse {
                case: case.clone(),
                typed: every,
                plain,
                toned,
            });
        }
    }
    measure
}

/// The `user` cases that are not the first candidate yet, and why (docs/spec.md, "Not met
/// yet", holds the same list for readers). A case comes off when it is fixed: the gate fails
/// while a listed case is first. A case joins only on purpose, with the reason in the pull
/// request. One did: `lokpaiprasat`, when the lexicon entry that answered it by lookup was
/// removed.
pub const USER_NOT_MET_YET: &[(&str, &str)] = &[
    (
        "kraikinkaikai",
        "ไก่ไข่ (laying hens) is a seen pair, while ไข่ไก่ after กิน is unseen and the compound is rare as a corpus token",
    ),
    (
        "popainai",
        "พอ is likelier than พ่อ on its own and before ไป; only the word after ไป, which a pair model cannot see, tells them apart",
    ),
    (
        "lokpaiprasat",
        "โรค ปลาย is not a pair in either corpus and ปลายประสาท has no count, so โลก and ไป win on their own counts; it was first only while the whole phrase sat in extra.tsv as one word",
    ),
    (
        "maha noydi",
        "maha is its own buffer, and on its own มหา is likelier than มา หา; หน่อยดิ, which settles it, is in the next buffer",
    ),
];

/// The numbers the spec gates, and what is wrong with them.
#[derive(Clone, PartialEq, Debug)]
pub struct Gates {
    /// The user's own examples. Every one has to be first, apart from [`USER_NOT_MET_YET`].
    pub user: Tally,
    /// The `user` cases that are not first and are listed in [`USER_NOT_MET_YET`].
    pub user_excused: Vec<String>,
    /// The `must` cases. First at least `MUST_FIRST_PERCENT`, in the first three at least
    /// `MUST_TOP3_PERCENT`.
    pub must: Tally,
    /// One line per gate that is not met, each starting `CAUSE:` and saying by how much.
    /// Empty when every gate is met.
    pub causes: Vec<String>,
}

impl Gates {
    /// Takes the gated numbers from a report and lists each gate they do not meet.
    pub fn of(report: &Report) -> Gates {
        let listed = |latin: &str| USER_NOT_MET_YET.iter().any(|(case, _)| *case == latin);
        let user_cases = || {
            report
                .outcomes
                .iter()
                .filter(|outcome| outcome.case.class == GateClass::User)
        };
        let not_first = |excused: bool| -> Vec<String> {
            user_cases()
                .filter(|outcome| !outcome.first && listed(&outcome.case.latin) == excused)
                .map(|outcome| outcome.case.latin.clone())
                .collect()
        };
        let mut gates = Gates {
            user: report.class(GateClass::User),
            user_excused: not_first(true),
            must: report.class(GateClass::Must),
            causes: Vec::new(),
        };
        let Gates { user, must, .. } = gates.clone();

        if user.cases == 0 {
            gates
                .causes
                .push("CAUSE: the set has no `user` cases, so their gate checks nothing.".into());
        }
        let failing = not_first(false);
        if !failing.is_empty() {
            let apart = match gates.user_excused.len() {
                0 => String::new(),
                excused => format!(" apart from the {excused} listed as not met yet"),
            };
            gates.causes.push(format!(
                "CAUSE: {} of {} `user` cases are not the first candidate; every one has to be{apart}. Not first: {}.",
                failing.len(),
                user.cases,
                failing.join(", ")
            ));
        }
        let fixed: Vec<&str> = user_cases()
            .filter(|outcome| outcome.first && listed(&outcome.case.latin))
            .map(|outcome| outcome.case.latin.as_str())
            .collect();
        if !fixed.is_empty() {
            gates.causes.push(format!(
                "CAUSE: these `user` cases are the first candidate now; take them off USER_NOT_MET_YET in crates/cli/src/eval.rs and off the table in docs/spec.md: {}.",
                fixed.join(", ")
            ));
        }

        if must.cases == 0 {
            gates
                .causes
                .push("CAUSE: the set has no `must` cases, so their gates check nothing.".into());
        }
        for (met, what, passed, wanted) in [
            (
                gates.must_first_met(),
                "the first candidate",
                must.first,
                MUST_FIRST_PERCENT,
            ),
            (
                gates.must_top3_met(),
                "in the first three",
                must.top3,
                MUST_TOP3_PERCENT,
            ),
        ] {
            if met || must.cases == 0 {
                continue;
            }
            let got = passed as f64 * 100.0 / must.cases as f64;
            let short = needed(must.cases, wanted) - passed;
            gates.causes.push(format!(
                "CAUSE: `must` cases are {what} {got:.1}% of the time ({passed} of {}); the gate is {wanted}%, missed by {:.1} points ({short} more case{}).",
                must.cases,
                wanted as f64 - got,
                if short == 1 { "" } else { "s" }
            ));
        }
        gates
    }

    /// Every `user` case is the first candidate, apart from the ones listed as not met yet,
    /// and there is at least one.
    pub fn user_met(&self) -> bool {
        self.user.cases > 0 && self.user.first + self.user_excused.len() == self.user.cases
    }

    /// Enough `must` cases are the first candidate.
    pub fn must_first_met(&self) -> bool {
        self.must.cases > 0 && self.must.first >= needed(self.must.cases, MUST_FIRST_PERCENT)
    }

    /// Enough `must` cases are among the first three candidates.
    pub fn must_top3_met(&self) -> bool {
        self.must.cases > 0 && self.must.top3 >= needed(self.must.cases, MUST_TOP3_PERCENT)
    }

    /// True when every gate is met.
    pub fn met(&self) -> bool {
        self.causes.is_empty()
    }
}

/// The fewest passing cases out of `cases` that reach `percent`.
pub fn needed(cases: usize, percent: usize) -> usize {
    (cases * percent).div_ceil(100)
}

/// Runs the evaluation set at `gold` through the real engine over the lexicon at `lexicon`
/// and returns the gated numbers. An error is a file that cannot be read, a lexicon the
/// engine refuses, or a line of the set that breaks its format.
pub fn run_gates(lexicon: &Path, gold: &Path) -> Result<Gates, String> {
    let bytes =
        std::fs::read(lexicon).map_err(|e| format!("cannot read {}: {e}", lexicon.display()))?;
    let engine = Engine::new(&bytes).map_err(|e| format!("{}: {e}", lexicon.display()))?;
    let cases = load(gold)?;
    Ok(Gates::of(&run(&engine, &cases)))
}

/// Reads and checks an evaluation set file. The error lists every bad line.
pub fn load(gold: &Path) -> Result<Vec<Case>, String> {
    let text = std::fs::read_to_string(gold)
        .map_err(|e| format!("cannot read {}: {e}", gold.display()))?;
    gold::parse(&text).map_err(|errors| {
        let mut message = format!(
            "{} has {} bad line{}:",
            gold.display(),
            errors.len(),
            if errors.len() == 1 { "" } else { "s" }
        );
        for error in errors {
            message.push_str(&format!("\n  {error}"));
        }
        message
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kunchai_core::toy::ToyEngine;

    /// Cases on consecutive lines from line 2, built directly so that one Latin string can
    /// carry several expectations.
    fn cases(lines: &[(&str, &str, GateClass, Kind)]) -> Vec<Case> {
        lines
            .iter()
            .enumerate()
            .map(|(index, (latin, thai, class, kind))| Case {
                line: index + 2,
                latin: latin.to_string(),
                thai: thai.to_string(),
                class: *class,
                kind: *kind,
            })
            .collect()
    }

    /// A report with `first` cases that were first, `top3_only` more that were only in the
    /// first three, and `missed` that were neither, all of one class.
    fn report_of(class: GateClass, first: usize, top3_only: usize, missed: usize) -> Report {
        let outcome = |n: usize, first: bool, top3: bool| Outcome {
            case: Case {
                line: n + 2,
                latin: format!("case{}", class.tag()),
                thai: "คน".into(),
                class,
                kind: Kind::Word,
            },
            got: String::new(),
            first,
            top3,
        };
        let mut outcomes = Vec::new();
        outcomes.extend((0..first).map(|n| outcome(n, true, true)));
        outcomes.extend((0..top3_only).map(|n| outcome(first + n, false, true)));
        outcomes.extend((0..missed).map(|n| outcome(first + top3_only + n, false, false)));
        Report { outcomes }
    }

    fn merged(reports: &[Report]) -> Report {
        Report {
            outcomes: reports.iter().flat_map(|r| r.outcomes.clone()).collect(),
        }
    }

    #[test]
    fn counts_first_and_top_three_with_the_toy_engine() {
        // The toy engine reads `kon` as คน, ก้น, ค้น and `mai` as ไม่, ไหม, ใหม่, in that order.
        let report = run(
            &ToyEngine::new(),
            &cases(&[
                ("kon", "คน", GateClass::User, Kind::Word),
                ("kon", "ค้น", GateClass::Stretch, Kind::Word),
                ("mai", "ไหม", GateClass::Stretch, Kind::Particle),
                ("narak", "น่ารัก", GateClass::Must, Kind::Word),
                ("narak", "น่าลัก", GateClass::Stretch, Kind::Word),
                ("zzz", "คน", GateClass::Must, Kind::Word),
            ]),
        );
        let passed: Vec<(bool, bool)> = report.outcomes.iter().map(|o| (o.first, o.top3)).collect();
        assert_eq!(
            passed,
            [
                (true, true),
                (false, true),
                (false, true),
                (true, true),
                (false, false),
                (false, false),
            ]
        );
        assert_eq!(report.outcomes[1].got, "คน");
        assert_eq!(report.outcomes[5].got, "zzz");
        assert_eq!(
            report.all(),
            Tally {
                cases: 6,
                first: 2,
                top3: 4
            }
        );
        assert_eq!(
            report.class(GateClass::Stretch),
            Tally {
                cases: 3,
                first: 0,
                top3: 2
            }
        );
        assert_eq!(
            report.kind(Kind::Word),
            Tally {
                cases: 5,
                first: 2,
                top3: 3
            }
        );
        let failing: Vec<usize> = report.failures().map(|o| o.case.line).collect();
        assert_eq!(failing, [3, 4, 6, 7]);
    }

    #[test]
    fn tone_digits_go_in_after_the_syllables_they_belong_to() {
        let places = [(3, Tone::Falling), (6, Tone::Falling)];
        assert_eq!(with_digits("maidai", &places), "mai2dai2");
        assert_eq!(with_digits("maidai", &places[1..]), "maidai2");
        assert_eq!(with_digits("mai'dai", &[(3, Tone::Falling)]), "mai2'dai");
        assert_eq!(with_digits("ma", &[(2, Tone::Mid)]), "ma0");
        assert_eq!(with_digits("ma", &[(2, Tone::Rising)]), "ma4");
        assert_eq!(with_digits("ma", &[]), "ma");
    }

    #[test]
    fn a_line_of_several_pieces_passes_only_if_every_piece_does() {
        let report = run(
            &ToyEngine::new(),
            &cases(&[
                ("kon narak", "คน น่ารัก", GateClass::Must, Kind::Phrase),
                ("kon narak", "ค้น น่ารัก", GateClass::Stretch, Kind::Phrase),
                ("kon zzz", "คน น่ารัก", GateClass::Stretch, Kind::Phrase),
                ("kon mai dee", "ก้น ใหม่ ดี", GateClass::Stretch, Kind::Phrase),
            ]),
        );
        let passed: Vec<(bool, bool)> = report.outcomes.iter().map(|o| (o.first, o.top3)).collect();
        assert_eq!(
            passed,
            [(true, true), (false, true), (false, false), (false, true)]
        );
        assert_eq!(report.outcomes[2].got, "คน zzz");
    }

    #[test]
    fn a_cut_takes_letters_off_the_end_and_keeps_at_least_three() {
        assert_eq!(cut_short("sawasdee", 1).as_deref(), Some("sawasde"));
        assert_eq!(cut_short("sawasdee", 2).as_deref(), Some("sawasd"));
        assert_eq!(cut_short("man'gai", 3).as_deref(), Some("man"));
        assert_eq!(cut_short("kon'", 1).as_deref(), None);
        assert_eq!(cut_short("khon'", 1).as_deref(), Some("kho"));
        assert_eq!(cut_short("kon", 1), None);
    }

    #[test]
    fn an_engine_with_no_completions_loses_nothing_and_gains_nothing() {
        let measure = measure_completions(
            &ToyEngine::new(),
            &cases(&[
                ("kon", "คน", GateClass::User, Kind::Word),
                ("narak", "น่ารัก", GateClass::Must, Kind::Word),
                ("kon narak", "คน น่ารัก", GateClass::Must, Kind::Phrase),
            ]),
        );
        assert_eq!(measure.lost, []);
        // Only `narak` is one piece, first, and long enough to cut, and only by one or two.
        for (cut, (with, without)) in (1..).zip(measure.cut) {
            assert_eq!(with, without);
            assert_eq!(with.cases, usize::from(cut < 3));
        }
        assert_eq!(measure.pushed_gold.out_of_top3, 0);
        assert_eq!(measure.pushed_short.off_page, 0);
        assert_eq!(measure.pushed_short.buffers, 26 * 26 + 26 * 26 * 26);
    }

    #[test]
    fn the_fewest_cases_that_reach_a_percentage() {
        assert_eq!(needed(20, 85), 17);
        assert_eq!(needed(21, 85), 18);
        assert_eq!(needed(100, 95), 95);
        assert_eq!(needed(1105, 85), 940);
        assert_eq!(needed(1, 85), 1);
        assert_eq!(needed(0, 85), 0);
    }

    #[test]
    fn the_gates_are_met_exactly_at_their_thresholds() {
        // 20 must cases: 17 first is 85%, 19 in the first three is 95%.
        let report = merged(&[
            report_of(GateClass::User, 3, 0, 0),
            report_of(GateClass::Must, 17, 2, 1),
            report_of(GateClass::Stretch, 0, 0, 9),
        ]);
        let gates = Gates::of(&report);
        assert_eq!(gates.causes, Vec::<String>::new());
        assert!(gates.met());
        assert_eq!(
            gates.must,
            Tally {
                cases: 20,
                first: 17,
                top3: 19
            }
        );
        assert_eq!(gates.must.first_percent(), Some(85.0));
        assert_eq!(gates.must.top3_percent(), Some(95.0));
        assert_eq!(gates.user.first_percent(), Some(100.0));
    }

    #[test]
    fn one_must_case_under_the_first_gate_fails_it_and_says_by_how_much() {
        let report = merged(&[
            report_of(GateClass::User, 3, 0, 0),
            report_of(GateClass::Must, 16, 3, 1),
        ]);
        let gates = Gates::of(&report);
        assert!(!gates.met());
        assert_eq!(
            gates.causes,
            [
                "CAUSE: `must` cases are the first candidate 80.0% of the time (16 of 20); the gate is 85%, missed by 5.0 points (1 more case)."
            ]
        );
    }

    #[test]
    fn one_must_case_under_the_top_three_gate_fails_it() {
        let report = merged(&[
            report_of(GateClass::User, 3, 0, 0),
            report_of(GateClass::Must, 18, 0, 2),
        ]);
        let gates = Gates::of(&report);
        assert_eq!(
            gates.causes,
            [
                "CAUSE: `must` cases are in the first three 90.0% of the time (18 of 20); the gate is 95%, missed by 5.0 points (1 more case)."
            ]
        );
    }

    #[test]
    fn one_user_case_that_is_not_first_fails_the_gate_and_is_named() {
        let report = merged(&[
            report_of(GateClass::User, 16, 1, 0),
            report_of(GateClass::Must, 20, 0, 0),
        ]);
        let gates = Gates::of(&report);
        assert_eq!(
            gates.causes,
            [
                "CAUSE: 1 of 17 `user` cases are not the first candidate; every one has to be. Not first: caseuser."
            ]
        );
    }

    #[test]
    fn stretch_cases_never_fail_a_gate() {
        let report = merged(&[
            report_of(GateClass::User, 1, 0, 0),
            report_of(GateClass::Must, 1, 0, 0),
            report_of(GateClass::Stretch, 0, 0, 50),
        ]);
        assert!(Gates::of(&report).met());
    }

    #[test]
    fn a_set_with_nothing_to_gate_does_not_pass() {
        let gates = Gates::of(&report_of(GateClass::Stretch, 5, 0, 0));
        assert_eq!(gates.causes.len(), 2);
        assert!(gates.causes[0].contains("no `user` cases"));
        assert!(gates.causes[1].contains("no `must` cases"));
        assert_eq!(gates.must.first_percent(), None);
    }

    #[test]
    fn every_gate_that_fails_is_listed() {
        let report = merged(&[
            report_of(GateClass::User, 0, 0, 2),
            report_of(GateClass::Must, 0, 0, 40),
        ]);
        let gates = Gates::of(&report);
        assert_eq!(gates.causes.len(), 3);
        assert!(
            gates
                .causes
                .iter()
                .all(|cause| cause.starts_with("CAUSE: "))
        );
        assert!(gates.causes[1].contains("missed by 85.0 points (34 more cases)"));
        assert!(gates.causes[2].contains("missed by 95.0 points (38 more cases)"));
    }
}
