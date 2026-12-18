//! Typed Latin to sound: which syllables a stretch of the buffer could spell, and what each
//! reading costs. See docs/spec.md, "Typed Latin to sound".
//!
//! The spellings and their costs are data, in `table`. This file compiles them once into
//! `SpellingTable` and answers one question for the decoder: starting at this letter, which
//! syllables could the user have meant, and where does each end?

use crate::prelude::*;
pub mod table;

use crate::convert::MAX_BUFFER;
use crate::phon::{Coda, Glide, Onset, Syl, Tone, Vowel};
use alloc::collections::BTreeMap;

/// A Latin buffer made ready for decoding: its letters in lower case, where the user forced
/// a syllable boundary with an apostrophe, and the tone digits typed after syllables.
#[derive(Clone, PartialEq, Debug)]
pub struct Buffer {
    letters: String,
    /// For each letter and one past the last: its byte position in the text as typed.
    offsets: Vec<usize>,
    /// For each letter: the first later letter that has an apostrophe or a tone digit before
    /// it, or the number of letters. A syllable that starts at the letter cannot reach past
    /// this.
    limits: Vec<u8>,
    /// For each letter and one past the last: the tone digit typed right after the letter
    /// before it, as `Tone::id` plus one, or 0 when there is none.
    tones: Vec<u8>,
    /// Whether any tone digit was typed.
    toned: bool,
    /// For each letter: whether an apostrophe was typed between it and the letter before.
    apostrophes: Vec<bool>,
}

impl Buffer {
    /// Reads a buffer as typed: ASCII letters, apostrophes, and tone digits `0` to `4`, each
    /// right after a letter. `None` if it holds anything else (a digit after a digit, after
    /// an apostrophe or at the start; a digit above 4), or is longer than [`MAX_BUFFER`]
    /// bytes.
    pub fn parse(latin: &str) -> Option<Buffer> {
        if latin.len() > MAX_BUFFER {
            return None;
        }
        let mut letters = String::with_capacity(latin.len());
        let mut offsets = Vec::with_capacity(latin.len() + 1);
        let mut forced = Vec::with_capacity(latin.len() + 1);
        let mut apostrophes = Vec::with_capacity(latin.len());
        let mut tones = Vec::with_capacity(latin.len() + 1);
        tones.push(0u8);
        let mut toned = false;
        // An apostrophe or a tone digit came since the last letter.
        let mut boundary = false;
        let mut apostrophe = false;
        let mut after_letter = false;
        for (at, byte) in latin.bytes().enumerate() {
            match byte {
                b'\'' => {
                    boundary = true;
                    apostrophe = true;
                    after_letter = false;
                }
                b'0'..=b'4' if after_letter => {
                    if let Some(tone) = tones.last_mut() {
                        *tone = byte - b'0' + 1;
                    }
                    toned = true;
                    boundary = true;
                    after_letter = false;
                }
                _ if byte.is_ascii_alphabetic() => {
                    letters.push(byte.to_ascii_lowercase() as char);
                    offsets.push(at);
                    forced.push(boundary);
                    apostrophes.push(apostrophe);
                    tones.push(0);
                    boundary = false;
                    apostrophe = false;
                    after_letter = true;
                }
                _ => return None,
            }
        }
        offsets.push(latin.len());
        let mut limits = vec![0u8; letters.len()];
        let mut limit = letters.len();
        for letter in (0..letters.len()).rev() {
            limits[letter] = limit as u8;
            if forced[letter] {
                limit = letter;
            }
        }
        Some(Buffer {
            letters,
            offsets,
            limits,
            tones,
            toned,
            apostrophes,
        })
    }

    /// The tone typed right after the letters before `stop`: the tone of a syllable that ends
    /// there. `None` when no digit follows them.
    pub fn tone(&self, stop: usize) -> Option<Tone> {
        match self.tones.get(stop) {
            Some(&typed) if typed > 0 => Tone::from_id(typed - 1),
            _ => None,
        }
    }

    /// Whether a tone digit was typed anywhere.
    pub fn has_tones(&self) -> bool {
        self.toned
    }

    /// The number of letters.
    pub fn len(&self) -> usize {
        self.letters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }

    /// The letters in lower case, apostrophes and tone digits left out.
    pub fn letters(&self) -> &str {
        &self.letters
    }

    /// The byte range, in the text as typed, of the letters `start..stop`. It takes in the
    /// tone digit and the apostrophes after its last letter, so that nothing is left over
    /// between two words.
    pub fn bytes(&self, start: usize, stop: usize) -> core::ops::Range<usize> {
        self.offsets[start]..self.consumed(stop)
    }

    /// How many bytes of the text as typed are used up once the letters before `stop` are:
    /// those letters and every tone digit and apostrophe up to the next letter.
    pub fn consumed(&self, stop: usize) -> usize {
        self.offsets[stop]
    }

    /// The byte, in the text as typed, one past the letter before `stop`: where the tone
    /// digit of a syllable that ends there is typed.
    pub fn after_letter(&self, stop: usize) -> usize {
        match stop.checked_sub(1) {
            Some(letter) => self.offsets[letter] + 1,
            None => 0,
        }
    }

    /// The furthest a syllable starting at `start` can reach.
    fn limit(&self, start: usize) -> usize {
        self.limits[start] as usize
    }

    /// When a tone digit ends the syllables that start at `start`, and the next letter
    /// follows that digit with no apostrophe between: the furthest the final consonant
    /// typed right after the digit may reach, if it also closes the syllable (`wa0nee`,
    /// วัน-นี้). `None` when a syllable from `start` ends at an apostrophe or at the end of
    /// the buffer.
    fn across(&self, start: usize) -> Option<usize> {
        let limit = self.limit(start);
        (limit < self.len() && self.tones[limit] > 0 && !self.apostrophes[limit])
            .then(|| self.limit(limit))
    }
}

/// One syllable the letters from some position could spell.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spelling {
    pub syl: Syl,
    /// One past the last letter the syllable uses.
    pub stop: u8,
    /// Where the next syllable starts. This is `stop`, unless the final consonant is shared
    /// with the next syllable (`wanee`): then it is where that consonant starts. A tone digit
    /// typed before a shared consonant (`wa0nee`) is at `next`, and is this syllable's.
    pub next: u8,
    /// From `table`, summed over the syllable's parts.
    pub cost: f32,
}

#[derive(Clone, Copy)]
struct Rime {
    vowel: Vowel,
    long: bool,
    coda: Coda,
    cost: f32,
    /// How many letters at the end spell a final consonant that the next syllable could
    /// share. Zero for an open syllable or one that ends in a glide.
    shared: u8,
}

/// A tree over letters, holding the readings of every spelling that ends at a node.
struct Letters<T> {
    /// For each node, the node each letter leads to; 0 (the root) means none.
    next: Vec<[u16; 26]>,
    /// For each node, where its readings start in `readings`; one more entry closes the last.
    start: Vec<u32>,
    readings: Vec<T>,
}

impl<T> Letters<T> {
    fn build(spellings: BTreeMap<&str, Vec<T>>) -> Letters<T> {
        let mut next = vec![[0u16; 26]];
        let mut held: Vec<Vec<T>> = vec![Vec::new()];
        for (spelling, readings) in spellings {
            let mut node = 0usize;
            for letter in spelling.bytes() {
                let slot = usize::from(letter - b'a');
                if next[node][slot] == 0 {
                    next[node][slot] = next.len() as u16;
                    next.push([0u16; 26]);
                    held.push(Vec::new());
                }
                node = usize::from(next[node][slot]);
            }
            held[node] = readings;
        }
        let mut start = vec![0u32];
        let mut readings = Vec::new();
        for node in held {
            readings.extend(node);
            start.push(readings.len() as u32);
        }
        Letters {
            next,
            start,
            readings,
        }
    }

    fn at(&self, node: usize) -> &[T] {
        &self.readings[self.start[node] as usize..self.start[node + 1] as usize]
    }

    /// The node `letter` leads to from `node`, if any spelling goes on that way.
    fn step(&self, node: usize, letter: u8) -> Option<usize> {
        match self.next[node][usize::from(letter - b'a')] {
            0 => None,
            next => Some(usize::from(next)),
        }
    }

    /// The node the letters lead to from the root, if any spelling begins with them.
    fn walk(&self, letters: &[u8]) -> Option<usize> {
        letters
            .iter()
            .try_fold(0, |node, &letter| self.step(node, letter))
    }

    /// The nodes below `node`, not `node` itself.
    fn below(&self, node: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let mut pending: Vec<usize> = self.children(node).collect();
        while let Some(at) = pending.pop() {
            found.push(at);
            pending.extend(self.children(at));
        }
        found
    }

    fn children(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        self.next[node]
            .iter()
            .filter(|&&next| next != 0)
            .map(|&next| usize::from(next))
    }
}

/// The longest end of a buffer that can be read as the beginning of a syllable not finished.
pub const MAX_BEGUN: usize = 6;

/// What the letters at the end of a buffer could be the beginning of: the syllables of which
/// some spelling the table accepts starts with those letters and is longer. See
/// `SpellingTable::begun`.
#[derive(Clone, Debug)]
pub struct Begun {
    /// No letters: any syllable at all.
    any: bool,
    parts: Vec<BegunPart>,
    /// The syllables the letters spell in full, in ascending order: they are typed, not
    /// begun, even where a longer spelling of them exists (`nee` of `neeh`).
    whole: Vec<Syl>,
}

/// One way the letters begin a syllable: its first consonant, its second (any, when not
/// typed yet), and which endings can still follow (any, when none is typed yet).
#[derive(Clone, Copy, Debug)]
struct BegunPart {
    onset: Onset,
    glide: Option<Glide>,
    /// A node of the endings' tree whose later nodes hold the endings that can follow.
    rime: Option<usize>,
    /// The cost of the first consonant, and of the second when it is typed or dropped.
    cost: f32,
}

impl Begun {
    /// The cost of reading the letters as the beginning of `syl`, or `None` when they are
    /// not a beginning of any spelling of it.
    pub fn cost(&self, table: &SpellingTable, syl: Syl) -> Option<f32> {
        if self.any {
            return Some(0.0);
        }
        if self.whole.binary_search(&syl).is_ok() {
            return None;
        }
        let ending = rime_key(syl.vowel(), syl.is_long(), syl.coda());
        self.parts
            .iter()
            .filter(|part| part.onset == syl.onset())
            .filter(|part| part.glide.is_none_or(|glide| glide == syl.glide()))
            .filter(|part| {
                part.rime
                    .is_none_or(|node| table.endings_below[node].binary_search(&ending).is_ok())
            })
            .map(|part| part.cost)
            .reduce(f32::min)
    }

    /// The first consonants the letters could begin, in ascending order, each once.
    pub fn onsets(&self) -> Option<Vec<Onset>> {
        if self.any {
            return None;
        }
        let mut onsets: Vec<Onset> = self.parts.iter().map(|part| part.onset).collect();
        onsets.sort_unstable();
        onsets.dedup();
        Some(onsets)
    }
}

/// A syllable's vowel, length and final as one number, as in the low bits of `Syl`.
fn rime_key(vowel: Vowel, long: bool, coda: Coda) -> u16 {
    Syl::new(Onset::None, Glide::None, vowel, long, coda).bits() & 0x1ff
}

/// The spelling table, compiled for lookup. Build it once and keep it.
pub struct SpellingTable {
    onsets: Letters<(Onset, f32)>,
    rimes: Letters<Rime>,
    /// For each node of `rimes`, the endings (`rime_key`) spelled at the nodes below it, in
    /// ascending order, each once.
    endings_below: Vec<Vec<u16>>,
}

impl Default for SpellingTable {
    fn default() -> SpellingTable {
        SpellingTable::new()
    }
}

impl SpellingTable {
    /// Compiles the rows of `table`.
    pub fn new() -> SpellingTable {
        let mut onsets: BTreeMap<&str, Vec<(Onset, f32)>> = BTreeMap::new();
        for &(spelling, onset, cost) in table::ONSETS {
            onsets.entry(spelling).or_default().push((onset, cost));
        }

        let mut rimes: BTreeMap<String, Vec<Rime>> = BTreeMap::new();
        let mut add =
            |spelling: String, vowel: Vowel, coda, short: f32, long: f32, shared: usize| {
                let readings = rimes.entry(spelling).or_default();
                for (is_long, cost) in [(false, short), (true, long)] {
                    // A diphthong has no short form, so its short column is never read.
                    if !cost.is_finite() || (vowel.is_diphthong() && !is_long) {
                        continue;
                    }
                    let rime = Rime {
                        vowel,
                        long: is_long,
                        coda,
                        cost,
                        shared: shared as u8,
                    };
                    let same = |known: &&mut Rime| {
                        (known.vowel, known.long, known.coda) == (vowel, is_long, coda)
                    };
                    match readings.iter_mut().find(same) {
                        Some(known) if known.cost <= cost => {}
                        Some(known) => *known = rime,
                        None => readings.push(rime),
                    }
                }
            };
        for &(final_spelling, coda, final_cost) in table::FINALS {
            let closed = is_consonant(coda);
            let shared = if closed { final_spelling.len() } else { 0 };
            let open_rows = table::VOWELS.iter();
            let closed_rows = table::CLOSED_VOWELS.iter().filter(|_| closed);
            for &(vowel_spelling, vowel, short, long) in open_rows.chain(closed_rows) {
                add(
                    format!("{vowel_spelling}{final_spelling}"),
                    vowel,
                    coda,
                    short + final_cost,
                    long + final_cost,
                    shared,
                );
            }
        }
        for &(spelling, vowel, coda, short, long) in table::RIMES {
            add(spelling.to_string(), vowel, coda, short, long, 0);
        }
        let rimes = rimes
            .iter()
            .map(|(spelling, readings)| (spelling.as_str(), readings.clone()))
            .collect();

        let rimes = Letters::build(rimes);
        let endings_below = (0..rimes.next.len())
            .map(|node| {
                let mut endings: Vec<u16> = (rimes.below(node).into_iter())
                    .flat_map(|below| rimes.at(below))
                    .map(|rime| rime_key(rime.vowel, rime.long, rime.coda))
                    .collect();
                endings.sort_unstable();
                endings.dedup();
                endings
            })
            .collect();
        SpellingTable {
            onsets: Letters::build(onsets),
            rimes,
            endings_below,
        }
    }

    /// What the letters from `start` to the end of the buffer could be the beginning of: a
    /// syllable some spelling of which starts with them and is longer. No letters begin any
    /// syllable. `None` when there are more than [`MAX_BEGUN`] letters, when an apostrophe
    /// or a tone digit comes among or after them (a digit ends a syllable, so letters with
    /// one are typed in full), or when they begin no syllable.
    pub fn begun(&self, buffer: &Buffer, start: usize) -> Option<Begun> {
        let end = buffer.len();
        if start > end || end - start > MAX_BEGUN || (start < end && buffer.limit(start) < end) {
            return None;
        }
        if start < end && buffer.tone(end).is_some() {
            return None;
        }
        if start == end {
            return Some(Begun {
                any: true,
                parts: Vec::new(),
                whole: Vec::new(),
            });
        }
        let typed = &buffer.letters.as_bytes()[start..end];
        let mut spelled = Vec::new();
        self.syllables(buffer, start, &mut spelled);
        let mut whole: Vec<Syl> = (spelled.iter())
            .filter(|spelling| usize::from(spelling.stop) == end && spelling.next == spelling.stop)
            .map(|spelling| spelling.syl)
            .collect();
        whole.sort_unstable();
        whole.dedup();
        let mut parts = Vec::new();
        // The letters are all or the start of a first consonant: any second and any ending.
        if let Some(node) = self.onsets.walk(typed) {
            let nodes = core::iter::once(node).chain(self.onsets.below(node));
            for at in nodes {
                for &(onset, cost) in self.onsets.at(at) {
                    let cost = if at == node { cost } else { 0.0 };
                    parts.push(BegunPart {
                        onset,
                        glide: None,
                        rime: None,
                        cost,
                    });
                }
            }
        }
        // A whole first consonant, then a second consonant typed or dropped, then the start
        // of an ending.
        for split in 0..typed.len() {
            let Some(node) = self.onsets.walk(&typed[..split]) else {
                break;
            };
            for &(onset, onset_cost) in self.onsets.at(node) {
                for &(letter, glide, glide_cost) in table::GLIDES {
                    if glide != Glide::None && !clusters(onset, glide) {
                        continue;
                    }
                    let rest = match letter.as_bytes() {
                        [] => &typed[split..],
                        [letter] if typed[split] == *letter => &typed[split + 1..],
                        _ => continue,
                    };
                    let rime = if rest.is_empty() {
                        None
                    } else {
                        match self.rimes.walk(rest) {
                            Some(at) if !self.endings_below[at].is_empty() => Some(at),
                            _ => continue,
                        }
                    };
                    parts.push(BegunPart {
                        onset,
                        glide: Some(glide),
                        rime,
                        cost: onset_cost + glide_cost,
                    });
                }
            }
        }
        (!parts.is_empty()).then_some(Begun {
            any: false,
            parts,
            whole,
        })
    }

    /// Fills `out` with every syllable the letters from `start` could spell, in ascending
    /// order of syllable, then `stop`, then `next`, each of those once at its lowest cost.
    /// Empty when `start` is not a letter of the buffer.
    pub fn syllables(&self, buffer: &Buffer, start: usize, out: &mut Vec<Spelling>) {
        out.clear();
        if start >= buffer.len() {
            return;
        }
        let letters = buffer.letters.as_bytes();
        let limit = buffer.limit(start);
        let across = buffer.across(start);

        let mut node = 0;
        let mut at = start;
        loop {
            for &(onset, cost) in self.onsets.at(node) {
                for &(typed, glide, glide_cost) in table::GLIDES {
                    if glide != Glide::None && !clusters(onset, glide) {
                        continue;
                    }
                    let rime_start = match typed.as_bytes() {
                        [] => at,
                        [letter] if at < limit && letters[at] == *letter => at + 1,
                        _ => continue,
                    };
                    self.rimes_from(
                        letters,
                        rime_start,
                        (limit, across),
                        onset,
                        glide,
                        cost + glide_cost,
                        out,
                    );
                }
            }
            if at >= limit {
                break;
            }
            match self.onsets.step(node, letters[at]) {
                Some(next) => node = next,
                None => break,
            }
            at += 1;
        }

        out.sort_unstable_by(|a, b| {
            (a.syl, a.stop, a.next)
                .cmp(&(b.syl, b.stop, b.next))
                .then(a.cost.total_cmp(&b.cost))
        });
        out.dedup_by_key(|spelling| (spelling.syl, spelling.stop, spelling.next));
    }

    /// Adds a syllable for every ending the letters from `start` spell, after the given first
    /// consonants. The ending stops at `limit`; with `across` (`Buffer::across`), a final
    /// consonant typed right after the tone digit at `limit` may also close it, where it
    /// could close it with no digit there, and starts the next syllable too.
    #[allow(clippy::too_many_arguments)]
    fn rimes_from(
        &self,
        letters: &[u8],
        start: usize,
        (limit, across): (usize, Option<usize>),
        onset: Onset,
        glide: Glide,
        cost: f32,
        out: &mut Vec<Spelling>,
    ) {
        let end = across.unwrap_or(limit);
        let mut node = 0;
        for stop in start + 1..=end {
            match self.rimes.step(node, letters[stop - 1]) {
                Some(next) => node = next,
                None => return,
            }
            for rime in self.rimes.at(node) {
                let spelling = Spelling {
                    syl: Syl::new(onset, glide, rime.vowel, rime.long, rime.coda),
                    stop: stop as u8,
                    next: stop as u8,
                    cost: cost + rime.cost,
                };
                if stop > limit {
                    // Past the digit only the final may be, all of it, with the vowel before
                    // the digit and a letter after the final to share it with.
                    let shared = usize::from(rime.shared);
                    if shared > 0 && stop - shared == limit && start < limit && stop < end {
                        out.push(Spelling {
                            next: limit as u8,
                            cost: spelling.cost
                                + table::SHARED_CONSONANT
                                + table::SHARED_ACROSS_A_DIGIT,
                            ..spelling
                        });
                    }
                    continue;
                }
                out.push(spelling);
                if rime.shared > 0 && stop < limit {
                    out.push(Spelling {
                        next: spelling.stop - rime.shared,
                        cost: spelling.cost + table::SHARED_CONSONANT,
                        ..spelling
                    });
                }
            }
        }
    }
}

/// True for the finals written with a consonant letter the next syllable could start with.
fn is_consonant(coda: Coda) -> bool {
    matches!(
        coda,
        Coda::K | Coda::T | Coda::P | Coda::N | Coda::M | Coda::Ng
    )
}

fn clusters(onset: Onset, glide: Glide) -> bool {
    table::CLUSTERS
        .iter()
        .any(|(first, seconds)| *first == onset && seconds.contains(&glide))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spell(latin: &str, start: usize) -> Vec<Spelling> {
        let buffer = Buffer::parse(latin).expect("letters and apostrophes");
        let mut out = Vec::new();
        SpellingTable::new().syllables(&buffer, start, &mut out);
        out
    }

    /// The cost of reading the whole of `latin` as this one syllable, if it can be.
    fn cost(latin: &str, syl: Syl) -> Option<f32> {
        let letters = latin.bytes().filter(|byte| *byte != b'\'').count();
        spell(latin, 0)
            .iter()
            .find(|s| s.syl == syl && s.stop as usize == letters && s.next == s.stop)
            .map(|s| s.cost)
    }

    fn syl(onset: Onset, glide: Glide, vowel: Vowel, long: bool, coda: Coda) -> Syl {
        Syl::new(onset, glide, vowel, long, coda)
    }

    fn plain(onset: Onset, vowel: Vowel, long: bool, coda: Coda) -> Syl {
        Syl::new(onset, Glide::None, vowel, long, coda)
    }

    #[test]
    fn every_row_is_lower_case_letters_with_a_cost_that_is_a_number() {
        let spellings = (table::ONSETS.iter().map(|row| (row.0, row.2)))
            .chain(table::GLIDES.iter().map(|row| (row.0, row.2)))
            .chain(table::FINALS.iter().map(|row| (row.0, row.2)));
        for (spelling, cost) in spellings {
            assert!(
                spelling.bytes().all(|b| b.is_ascii_lowercase()),
                "{spelling}"
            );
            assert!(cost.is_finite() && cost >= 0.0, "{spelling}");
        }
        let lengths = (table::VOWELS.iter().map(|row| (row.0, row.2, row.3)))
            .chain(table::CLOSED_VOWELS.iter().map(|row| (row.0, row.2, row.3)))
            .chain(table::RIMES.iter().map(|row| (row.0, row.3, row.4)));
        for (spelling, short, long) in lengths {
            assert!(
                !spelling.is_empty() && spelling.bytes().all(|b| b.is_ascii_lowercase()),
                "{spelling}"
            );
            for cost in [short, long] {
                assert!(cost == table::NO || (cost.is_finite() && cost >= 0.0));
            }
            assert!(
                short != table::NO || long != table::NO,
                "{spelling} is never read"
            );
        }
    }

    #[test]
    fn every_sound_has_a_free_spelling() {
        for &onset in Onset::ALL {
            assert!(
                table::ONSETS
                    .iter()
                    .any(|row| row.1 == onset && row.2 == 0.0),
                "{onset:?}"
            );
        }
        for &coda in Coda::ALL {
            assert!(
                table::FINALS
                    .iter()
                    .any(|row| row.1 == coda && row.2 == 0.0),
                "{coda:?}"
            );
        }
        for &vowel in Vowel::ALL {
            for long in [false, true] {
                if vowel.is_diphthong() && !long {
                    continue;
                }
                let best = table::VOWELS
                    .iter()
                    .filter(|row| row.1 == vowel)
                    .map(|row| if long { row.3 } else { row.2 })
                    .fold(table::NO, f32::min);
                assert!(best <= 0.3, "{vowel:?} long={long} costs at least {best}");
            }
        }
    }

    #[test]
    fn bare_k_is_either_sound_and_kh_and_g_are_one() {
        let kon = |onset| plain(onset, Vowel::O, false, Coda::N);
        assert_eq!(cost("kon", kon(Onset::Kh)), Some(0.0));
        assert_eq!(cost("kon", kon(Onset::K)), Some(0.0));
        assert_eq!(cost("khon", kon(Onset::Kh)), Some(0.0));
        assert_eq!(cost("khon", kon(Onset::K)), None);
        assert_eq!(cost("gon", kon(Onset::K)), Some(0.0));
        assert_eq!(cost("gon", kon(Onset::Kh)), None);
    }

    #[test]
    fn bp_and_dt_are_unaspirated_and_ph_and_th_are_aspirated() {
        let pai = |onset| plain(onset, Vowel::A, false, Coda::Y);
        assert_eq!(cost("bpai", pai(Onset::P)), Some(0.0));
        assert_eq!(cost("bpai", pai(Onset::Ph)), None);
        assert_eq!(cost("phai", pai(Onset::Ph)), Some(0.0));
        assert_eq!(cost("phai", pai(Onset::P)), None);
        assert_eq!(cost("pai", pai(Onset::P)), cost("pai", pai(Onset::Ph)));
        let tong = |onset| plain(onset, Vowel::O, false, Coda::Ng);
        assert_eq!(cost("dtong", tong(Onset::T)), Some(0.0));
        assert_eq!(cost("dtong", tong(Onset::Th)), None);
        assert_eq!(cost("thong", tong(Onset::Th)), Some(0.0));
        assert_eq!(cost("thong", tong(Onset::T)), None);
    }

    #[test]
    fn j_is_only_the_unaspirated_sound_and_ch_prefers_the_aspirated() {
        let cai = |onset| plain(onset, Vowel::A, false, Coda::Y);
        assert_eq!(cost("jai", cai(Onset::C)), Some(0.0));
        assert_eq!(cost("jai", cai(Onset::Ch)), None);
        assert_eq!(cost("chai", cai(Onset::Ch)), Some(0.0));
        assert!(cost("chai", cai(Onset::C)).expect("ch can be จ") > 0.0);
    }

    #[test]
    fn r_and_l_cross_at_a_cost() {
        let rok = |onset| plain(onset, Vowel::O, true, Coda::K);
        let right = cost("lok", rok(Onset::L)).expect("l is ล");
        let crossed = cost("lok", rok(Onset::R)).expect("l can be ร");
        assert!(crossed > right);
        let khrai = |glide| syl(Onset::Kh, glide, Vowel::A, false, Coda::Y);
        assert_eq!(cost("krai", khrai(Glide::R)), Some(0.0));
        assert!(cost("klai", khrai(Glide::R)).expect("l can be the r of a cluster") > 0.0);
    }

    #[test]
    fn a_cluster_may_lose_its_second_consonant_at_a_cost() {
        let plai = syl(Onset::P, Glide::L, Vowel::A, true, Coda::Y);
        let pai = plain(Onset::P, Vowel::A, true, Coda::Y);
        let full = cost("plai", plai).expect("pl is written");
        let dropped = cost("pai", plai).expect("the l may be dropped");
        assert!(dropped > full);
        assert!(dropped > cost("pai", pai).expect("pai as written"));
        // น does not start a cluster, so nothing is ever dropped after it.
        assert_eq!(
            cost("na", syl(Onset::N, Glide::R, Vowel::A, true, Coda::None)),
            None
        );
    }

    #[test]
    fn ee_and_oo_are_the_chat_vowels() {
        assert_eq!(
            cost("dee", plain(Onset::D, Vowel::I, true, Coda::None)),
            Some(0.0)
        );
        assert_eq!(
            cost("dee", plain(Onset::D, Vowel::E, true, Coda::None)),
            None
        );
        assert_eq!(
            cost("doo", plain(Onset::D, Vowel::U, true, Coda::None)),
            Some(0.0)
        );
        assert_eq!(
            cost("doo", plain(Onset::D, Vowel::O, true, Coda::None)),
            None
        );
    }

    #[test]
    fn length_is_a_preference_in_both_directions() {
        let di = |long| plain(Onset::D, Vowel::I, long, Coda::None);
        assert!(cost("di", di(false)) < cost("di", di(true)));
        assert!(cost("dee", di(true)) < cost("dee", di(false)));
        let ma = |long| plain(Onset::M, Vowel::A, long, Coda::None);
        assert!(cost("ma", ma(false)) < cost("ma", ma(true)));
        assert!(cost("maa", ma(true)) < cost("maa", ma(false)));
        assert_eq!(cost("mar", ma(false)), None);
    }

    #[test]
    fn u_is_short_a_only_before_a_final_consonant() {
        let khrap = syl(Onset::Kh, Glide::R, Vowel::A, false, Coda::P);
        assert!(cost("krub", khrap).is_some());
        assert!(cost("tum", plain(Onset::Th, Vowel::A, false, Coda::M)).is_some());
        assert_eq!(
            cost("ku", plain(Onset::K, Vowel::A, false, Coda::None)),
            None
        );
        assert_eq!(cost("kuy", plain(Onset::K, Vowel::A, false, Coda::Y)), None);
        assert_eq!(
            cost("krub", syl(Onset::Kh, Glide::R, Vowel::A, true, Coda::P)),
            None
        );
    }

    #[test]
    fn or_is_the_open_o_and_at_a_higher_cost_the_central_vowel() {
        let co = plain(Onset::C, Vowel::Oo, true, Coda::None);
        let coe = plain(Onset::C, Vowel::Oe, true, Coda::None);
        assert_eq!(cost("jor", co), Some(0.0));
        assert!(cost("jor", coe).expect("or can be เออ") > 0.0);
        assert_eq!(cost("jer", coe), Some(0.0));
        assert!(cost("jur", coe).is_some());
    }

    #[test]
    fn diphthongs_and_glide_endings_are_spelled_many_ways() {
        let cases: &[(&str, Syl)] = &[
            ("mai", plain(Onset::M, Vowel::A, false, Coda::Y)),
            ("may", plain(Onset::M, Vowel::A, false, Coda::Y)),
            ("rao", plain(Onset::R, Vowel::A, false, Coda::W)),
            ("row", plain(Onset::R, Vowel::A, false, Coda::W)),
            ("raw", plain(Onset::R, Vowel::A, false, Coda::W)),
            ("diao", plain(Onset::D, Vowel::Ia, true, Coda::W)),
            ("diew", plain(Onset::D, Vowel::Ia, true, Coda::W)),
            ("deaw", plain(Onset::D, Vowel::Ia, true, Coda::W)),
            ("meow", plain(Onset::M, Vowel::Ia, true, Coda::W)),
            ("laew", plain(Onset::L, Vowel::Ae, true, Coda::W)),
            ("leaw", plain(Onset::L, Vowel::Ae, true, Coda::W)),
            ("noi", plain(Onset::N, Vowel::Oo, true, Coda::Y)),
            ("noy", plain(Onset::N, Vowel::Oo, true, Coda::Y)),
            ("kui", plain(Onset::Kh, Vowel::U, false, Coda::Y)),
            ("suay", plain(Onset::S, Vowel::Ua, true, Coda::Y)),
            ("nueay", plain(Onset::N, Vowel::Uea, true, Coda::Y)),
            ("loey", plain(Onset::L, Vowel::Oe, true, Coda::Y)),
            ("loei", plain(Onset::L, Vowel::Oe, true, Coda::Y)),
            ("leoy", plain(Onset::L, Vowel::Oe, true, Coda::Y)),
            ("talay", plain(Onset::L, Vowel::E, true, Coda::None)),
            ("hiw", plain(Onset::H, Vowel::I, false, Coda::W)),
            ("rew", plain(Onset::R, Vowel::E, false, Coda::W)),
        ];
        for &(latin, syl) in cases {
            let start = latin.len() - latin.trim_start_matches("ta").len();
            let found = spell(latin, start)
                .iter()
                .any(|s| s.syl == syl && s.stop as usize == latin.len());
            assert!(found, "{latin} does not spell {syl}");
        }
    }

    #[test]
    fn finals_collapse() {
        let cases: &[(&[&str], Coda)] = &[
            (&["mak", "mag"], Coda::K),
            (&["mat", "mad", "mas", "maj", "mach", "math"], Coda::T),
            (&["map", "mab", "maf"], Coda::P),
            (&["man", "mal", "mar"], Coda::N),
        ];
        for &(spellings, coda) in cases {
            for latin in spellings {
                let syl = plain(Onset::M, Vowel::A, false, coda);
                assert!(
                    cost(latin, syl).is_some(),
                    "{latin} does not end in {coda:?}"
                );
            }
        }
        assert_eq!(cost("mat", plain(Onset::M, Vowel::A, false, Coda::K)), None);
    }

    #[test]
    fn a_final_consonant_can_also_start_the_next_syllable() {
        let wan = plain(Onset::W, Vowel::A, false, Coda::N);
        let all = spell("wanee", 0);
        let whole = all.iter().find(|s| s.syl == wan && s.next == 3);
        let shared = all.iter().find(|s| s.syl == wan && s.next == 2);
        let (whole, shared) = (whole.expect("wan"), shared.expect("wan sharing its n"));
        assert_eq!((whole.stop, shared.stop), (3, 3));
        assert_eq!(shared.cost, whole.cost + table::SHARED_CONSONANT);
        // Two letters are shared when two letters spell the final.
        let yang = plain(Onset::Y, Vowel::A, false, Coda::Ng);
        assert!(
            spell("yangai", 0)
                .iter()
                .any(|s| s.syl == yang && s.stop == 4 && s.next == 2)
        );
        // Nothing follows the final, so there is nothing to share it with.
        assert!(spell("wan", 0).iter().all(|s| s.next == s.stop));
        // A glide ending is a vowel letter and is not shared.
        let mai = plain(Onset::M, Vowel::A, false, Coda::Y);
        assert!(
            spell("maia", 0)
                .iter()
                .all(|s| s.syl != mai || s.next == s.stop)
        );
    }

    #[test]
    fn an_apostrophe_ends_the_syllable() {
        let wan = plain(Onset::W, Vowel::A, false, Coda::N);
        let wa = plain(Onset::W, Vowel::A, false, Coda::None);
        let stops = |latin: &str, syl: Syl| -> Vec<(u8, u8)> {
            let found = spell(latin, 0);
            found
                .iter()
                .filter(|s| s.syl == syl)
                .map(|s| (s.stop, s.next))
                .collect()
        };
        assert_eq!(stops("wanee", wan), [(3, 2), (3, 3)]);
        assert_eq!(stops("wan'ee", wan), [(3, 3)]);
        assert_eq!(stops("wa'nee", wan), []);
        assert_eq!(stops("wa'nee", wa), [(2, 2)]);
        assert!(spell("wa'nee", 0).iter().all(|s| s.stop <= 2));
    }

    /// The cost of reading the end of `latin` from `start` as the beginning of `syl`.
    fn begins(latin: &str, start: usize, syl: Syl) -> Option<f32> {
        let table = SpellingTable::new();
        let buffer = Buffer::parse(latin).expect("letters and apostrophes");
        table.begun(&buffer, start)?.cost(&table, syl)
    }

    #[test]
    fn the_end_of_a_buffer_can_begin_a_syllable() {
        let dee = plain(Onset::D, Vowel::I, true, Coda::None);
        let khun = plain(Onset::Kh, Vowel::U, false, Coda::N);
        let chop = plain(Onset::Ch, Vowel::Oo, true, Coda::P);
        // A first consonant alone, whole or begun: `d` of ดี, `k` of `kh`.
        assert_eq!(begins("sawasd", 5, dee), Some(0.0));
        assert_eq!(begins("kobk", 3, khun), Some(0.0));
        // Into the vowel: `khu` of `khun`, `cho` of `chop`.
        assert_eq!(begins("khobkhu", 4, khun), Some(0.0));
        assert!(begins("cho", 0, chop).is_some());
        // Nothing left begins anything.
        assert_eq!(begins("sawas", 5, dee), Some(0.0));
        // Letters that cannot start a spelling of the syllable.
        assert_eq!(begins("sawasd", 5, khun), None);
        assert_eq!(begins("sawasd", 4, dee), None);
        // An ending must still be able to follow what is typed of it.
        let dok = plain(Onset::D, Vowel::O, false, Coda::K);
        assert_eq!(begins("adoo", 1, dok), None);
        // Letters that spell a syllable in full do not begin it, though a longer spelling
        // of it exists (`neeh`, `kah`); they still begin a longer syllable.
        let nee = plain(Onset::N, Vowel::I, true, Coda::None);
        assert_eq!(begins("nee", 0, nee), None);
        assert_eq!(
            begins("ka", 0, plain(Onset::K, Vowel::A, false, Coda::None)),
            None
        );
        assert!(begins("ka", 0, plain(Onset::K, Vowel::A, false, Coda::N)).is_some());
        assert!(begins("khu", 0, khun).is_some());
        // Too many letters, or an apostrophe among them.
        let table = SpellingTable::new();
        let long = Buffer::parse("abcdefgh").expect("letters");
        assert!(table.begun(&long, 0).is_none());
        let broken = Buffer::parse("k'h").expect("letters");
        assert!(table.begun(&broken, 0).is_none());
        assert!(table.begun(&broken, 1).is_some());
    }

    #[test]
    fn a_buffer_keeps_byte_positions_of_what_was_typed() {
        let buffer = Buffer::parse("Wan'Nee").expect("letters and an apostrophe");
        assert_eq!(buffer.letters(), "wannee");
        assert_eq!(buffer.bytes(0, 3), 0..4);
        assert_eq!(buffer.bytes(3, 6), 4..7);
        assert_eq!(buffer.consumed(6), 7);
        assert_eq!(Buffer::parse("kon5"), None);
        assert_eq!(Buffer::parse("kon "), None);
        assert_eq!(Buffer::parse("คน"), None);
        assert_eq!(Buffer::parse(&"a".repeat(MAX_BUFFER + 1)), None);
        assert_eq!(Buffer::parse("''").map(|b| b.len()), Some(0));
    }

    #[test]
    fn a_tone_digit_belongs_to_the_letter_before_it() {
        let buffer = Buffer::parse("Mai2dai2'krub").expect("letters, tones and an apostrophe");
        assert_eq!(buffer.letters(), "maidaikrub");
        assert!(buffer.has_tones());
        let typed: Vec<Option<Tone>> = (0..=buffer.len()).map(|stop| buffer.tone(stop)).collect();
        let mut wanted = vec![None; 11];
        wanted[3] = Some(Tone::Falling);
        wanted[6] = Some(Tone::Falling);
        assert_eq!(typed, wanted);
        // A word takes its tone digit and the apostrophes after it.
        assert_eq!(buffer.bytes(0, 3), 0..4);
        assert_eq!(buffer.bytes(3, 6), 4..9);
        assert_eq!(buffer.consumed(6), 9);
        assert_eq!(buffer.after_letter(3), 3);
        assert_eq!(buffer.after_letter(6), 7);
        assert_eq!(buffer.after_letter(10), 13);
        assert!(!Buffer::parse("maidai").expect("letters").has_tones());
        for tone in Tone::ALL {
            let typed = format!("ma{}", tone.id());
            assert_eq!(Buffer::parse(&typed).expect("a tone").tone(2), Some(*tone));
        }
        // A digit that is not right after a letter is not a tone, and 5 to 9 never are.
        for refused in ["4ma", "ma44", "ma'4", "ma5", "ma9", "4", "ma4 "] {
            assert_eq!(Buffer::parse(refused), None, "{refused}");
        }
        assert!(Buffer::parse("ma4'").is_some());
        // Digits count towards the longest buffer.
        let full = "ma4".repeat(MAX_BUFFER / 3) + "m";
        assert_eq!(full.len(), MAX_BUFFER);
        assert!(Buffer::parse(&full).is_some());
        assert_eq!(Buffer::parse(&(full + "4")), None);
    }

    #[test]
    fn a_tone_digit_ends_the_syllable() {
        let wan = plain(Onset::W, Vowel::A, false, Coda::N);
        let wa = plain(Onset::W, Vowel::A, false, Coda::None);
        let stops = |latin: &str, syl: Syl| -> Vec<(u8, u8)> {
            let found = spell(latin, 0);
            found
                .iter()
                .filter(|s| s.syl == syl)
                .map(|s| (s.stop, s.next))
                .collect()
        };
        // Typed after the final, the digit leaves it to the first syllable alone.
        assert_eq!(stops("wan0ee", wan), [(3, 3)]);
        // Typed before it, the final may close the syllable the digit ends and start the
        // next, as with no digit there, at the cost of sharing it and a little more.
        assert_eq!(stops("wa0nee", wan), [(3, 2)]);
        assert_eq!(stops("wa0nee", wa), [(2, 2)]);
        let across = spell("wa0nee", 0);
        let across = across.iter().find(|s| s.syl == wan).expect("wan");
        let without = spell("wanee", 0);
        let without = (without.iter())
            .find(|s| s.syl == wan && s.next == 2)
            .expect("wan sharing its n");
        assert_eq!(across.cost, without.cost + table::SHARED_ACROSS_A_DIGIT);
        // Nothing but the final goes past the digit: no vowel, no first consonant, and no
        // syllable whose letters all come after it.
        assert!(
            spell("wa0nee", 0)
                .iter()
                .all(|s| s.stop <= 2 || s.next == 2)
        );
        assert_eq!(stops("w0anee", wan), []);
        assert_eq!(stops("w0anee", wa), []);
        // Two letters of a final go past it together (`ya0ngai`, ยัง-ไง).
        let yang = plain(Onset::Y, Vowel::A, false, Coda::Ng);
        assert!(
            spell("ya0ngai", 0)
                .iter()
                .any(|s| s.syl == yang && s.stop == 4 && s.next == 2)
        );
        // But not one letter of it on each side of the digit (`yan0gai`).
        assert_eq!(stops("yan0gai", yang), []);
        assert!(spell("yan0gai", 0).iter().all(|s| s.stop <= 3));
        // An apostrophe after the digit keeps the final to the next syllable, as one alone.
        assert_eq!(stops("wa0'nee", wan), []);
        // A final with nothing after it to share it with, or after it another digit.
        assert_eq!(stops("wa0n", wan), []);
        assert_eq!(stops("wa0n3ee", wan), []);
        assert_eq!(stops("wa0n'ee", wan), []);
        // A letter that is no final consonant is not shared: `h`, and the glide `y`.
        assert!(spell("ma4hai", 0).iter().all(|s| s.stop <= 2));
        assert!(spell("ma4yai", 0).iter().all(|s| s.stop <= 2));
        // Two in a row: each syllable shares the consonant after its own digit.
        let nak = plain(Onset::N, Vowel::A, false, Coda::K);
        assert_eq!(stops("wa0na0kee", wan), [(3, 2)]);
        assert!(
            spell("wa0na0kee", 2)
                .iter()
                .any(|s| s.syl == nak && (s.stop, s.next) == (5, 4))
        );
        // Letters with a digit after them are typed in full: they begin nothing.
        let table = SpellingTable::new();
        let toned = Buffer::parse("sawat1d").expect("a tone");
        assert!(table.begun(&toned, 5).is_some());
        assert!(table.begun(&toned, 4).is_none());
        let ended = Buffer::parse("sawat1").expect("a tone");
        assert!(table.begun(&ended, 5).is_some());
        assert!(table.begun(&ended, 2).is_none());
        assert!(table.begun(&ended, 4).is_none());
    }

    /// The syllables of a buffer with digits are those of the same letters with no digit
    /// (apostrophes kept) that end before the first digit and, where one does, share no
    /// final across it; and besides, those that share the final typed right after the digit
    /// with nothing else past it, at `SHARED_ACROSS_A_DIGIT` more. With no digit typed, the
    /// two lists are one: the digits change nothing else.
    #[test]
    fn a_digit_keeps_the_syllables_of_the_same_letters_that_fit_around_it() {
        const PIECES: &[&str] = &[
            "wa", "nee", "sa", "pa", "ta", "ya", "kon", "mai", "ng", "ai", "d", "t", "n", "k",
            "ee", "o", "rot", "dee", "ka", "ra", "kom", "yu", "pe", "m", "s", "lai", "gai", "gan",
            "tan",
        ];
        let table = SpellingTable::new();
        let (mut toned, mut plain) = (Vec::new(), Vec::new());
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut crossed = 0;
        for _ in 0..3_000 {
            let mut latin = String::new();
            for _ in 0..1 + next() % 8 {
                latin.push_str(PIECES[next() as usize % PIECES.len()]);
                match next() % 6 {
                    0 | 1 => latin.push(char::from(b'0' + (next() % 5) as u8)),
                    2 => latin.push('\''),
                    3 => {
                        latin.push(char::from(b'0' + (next() % 5) as u8));
                        latin.push('\'');
                    }
                    _ => {}
                }
            }
            let Some(buffer) = Buffer::parse(&latin) else {
                continue;
            };
            let bare: String = latin.chars().filter(|c| !c.is_ascii_digit()).collect();
            let without = Buffer::parse(&bare).expect("letters and apostrophes");
            assert_eq!(buffer.letters(), without.letters());
            for start in 0..buffer.len() {
                table.syllables(&buffer, start, &mut toned);
                table.syllables(&without, start, &mut plain);
                let limit = buffer.limit(start);
                let across = buffer.across(start);
                let mut wanted: Vec<Spelling> = Vec::new();
                for &s in &plain {
                    let (stop, next) = (usize::from(s.stop), usize::from(s.next));
                    if stop <= limit && (next == stop || stop < limit) {
                        wanted.push(s);
                    } else if across.is_some_and(|end| next == limit && limit < stop && stop < end)
                    {
                        wanted.push(Spelling {
                            cost: s.cost + table::SHARED_ACROSS_A_DIGIT,
                            ..s
                        });
                    }
                }
                crossed += toned.iter().filter(|s| usize::from(s.stop) > limit).count();
                assert_eq!(toned, wanted, "{latin} from {start}");
                if !buffer.has_tones() {
                    assert_eq!(toned, plain, "{latin} from {start}");
                }
            }
        }
        assert!(
            crossed > 500,
            "only {crossed} syllables shared a final across a digit"
        );
    }

    #[test]
    fn any_letters_give_well_formed_syllables() {
        let table = SpellingTable::new();
        let mut out = Vec::new();
        let mut state = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..2_000 {
            let mut latin = String::new();
            for _ in 0..1 + state % 24 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                latin.push(match state % 29 {
                    26.. => '\'',
                    letter => (b'a' + letter as u8) as char,
                });
            }
            let buffer = Buffer::parse(&latin).expect("letters and apostrophes");
            for start in 0..=buffer.len() {
                table.syllables(&buffer, start, &mut out);
                for spelling in &out {
                    let (stop, next) = (spelling.stop as usize, spelling.next as usize);
                    assert!(
                        start < next && next <= stop && stop <= buffer.len(),
                        "{latin}"
                    );
                    assert!(spelling.cost.is_finite() && spelling.cost >= 0.0, "{latin}");
                }
                assert!(out.len() < 2_000, "{latin} gives {} syllables", out.len());
            }
        }
    }
}
