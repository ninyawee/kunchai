//! The lattice: every lexicon word that the letters from each position could spell.
//!
//! From each position a word can start at, the sound index is walked one syllable at a time
//! with the syllables the letters there could spell. Each word passed on the way is an edge.
//!
//! The index knows no tones. When the buffer holds tone digits, the walk carries the tones
//! typed after the syllables it has matched (`Typed`), and each word passed is asked how many
//! of its syllables are said with another tone (`Edge::misses`).

use super::search::Arc;
use super::{
    COMPLETION_TYPED, Decoder, EDGES_PER_START, STEPS_PER_START, WORDS_PER_SPAN, tone_cost,
};
use crate::latin::{Buffer, MAX_BEGUN, Spelling};
use crate::lexicon::{SoundIndex, SoundNode};
use crate::phon::Tone;
use crate::prelude::*;

/// The tones typed after the syllables of one word, from its first: for each syllable three
/// bits, `Tone::id` plus one, or 0 when no digit follows it. There is room for 63 syllables,
/// which is more than a buffer with a digit in it can hold.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]
pub(crate) struct Typed([u64; 3]);

impl Typed {
    const PER_PART: usize = 21;

    /// The same with `tone` typed after syllable number `depth`.
    fn with(mut self, depth: usize, tone: Option<Tone>) -> Typed {
        if let (Some(tone), Some(part)) = (tone, self.0.get_mut(depth / Typed::PER_PART)) {
            *part |= u64::from(tone.id() + 1) << (depth % Typed::PER_PART * 3);
        }
        self
    }

    /// True when no tone was typed after any syllable.
    pub(crate) fn is_empty(self) -> bool {
        self.0 == [0; 3]
    }

    /// How many syllables have a typed tone that is not their tone in `tones`, a reading's
    /// tones from its first syllable.
    pub(crate) fn misses(self, tones: &[Tone]) -> u8 {
        if self.is_empty() {
            return 0;
        }
        let mut misses = 0u8;
        for (depth, tone) in tones.iter().enumerate() {
            let Some(part) = self.0.get(depth / Typed::PER_PART) else {
                break;
            };
            let typed = (part >> (depth % Typed::PER_PART * 3)) & 7;
            if typed != 0 && typed != u64::from(tone.id()) + 1 {
                misses = misses.saturating_add(1);
            }
        }
        misses
    }
}

/// One lexicon word read from a stretch of the buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub word: u32,
    /// Which reading of the word matched: `Sounding::reading`.
    pub reading: u32,
    /// The first letter of the word.
    pub start: u8,
    /// One past its last letter.
    pub stop: u8,
    /// Where the next word starts: `stop`, or earlier when the last consonant is shared.
    pub next: u8,
    /// The summed spelling cost of its syllables, unweighted.
    pub spelling: f32,
    /// The reading's penalty, unweighted.
    pub penalty: f32,
    /// How many of its syllables the reading says with another tone than the digit typed
    /// after them. Zero when the buffer holds no digits. A word whose edge has misses
    /// contradicts what was typed, and the user's memory does not help it there.
    pub misses: u8,
    /// What the user's memory takes off whatever the word before.
    pub memory: f32,
    /// Where this edge's lifts that hold only after one word start and end in
    /// `Lattice::lifts`.
    pub lifts: (u32, u32),
    /// What the edge adds to a path whatever comes before it: weighted spelling and penalty,
    /// the cost per word, the tone cost of each miss, less `memory`.
    pub fixed: f32,
}

/// A place a walk through the sound index reached close to the end of the buffer: the first
/// syllables of the words below `node` are spelled by the letters from `start` to `next`,
/// and a completion may read the letters after `next` as the beginning of the syllable after.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Begun {
    pub node: SoundNode,
    pub start: u8,
    pub next: u8,
    /// How many syllables lead to `node`.
    pub depth: u8,
    /// The summed spelling cost of those syllables, unweighted.
    pub spelling: f32,
    /// The tones typed after those syllables, as a place in `Lattice::typed`: 0 when none
    /// was typed, as in every buffer without digits.
    pub typed: u32,
}

/// Every edge of a word spelled in full, ordered by `start`, then the completions, which
/// end the buffer (`Edge::stop` is its length).
pub(crate) struct Lattice {
    pub edges: Vec<Edge>,
    /// How many of `edges` are words spelled in full; the rest are completions.
    pub whole: usize,
    /// The places walks reached near the end of the buffer, for completions.
    pub begun: Vec<Begun>,
    /// The different tones typed before those places, each once; the first is none typed.
    pub typed: Vec<Typed>,
    /// The user's memory for one word after another: the word before, and how much the
    /// edge is made cheaper after it. Edges point into this with `Edge::lifts`.
    pub lifts: Vec<(u32, f32)>,
    /// For each letter, where its edges start in `edges`; one more entry closes the last.
    first: Vec<u32>,
}

impl Lattice {
    /// The edges that start at `letter`.
    pub(crate) fn starting_at(&self, letter: usize) -> &[Edge] {
        &self.edges[self.first[letter] as usize..self.first[letter + 1] as usize]
    }

    /// The edges that start at `letter`, each with its position in `edges`.
    pub(crate) fn numbered_at(&self, letter: usize) -> impl Iterator<Item = (u32, &Edge)> {
        let first = self.first[letter];
        (first..).zip(self.starting_at(letter))
    }

    /// What the user's memory takes off `edge` when `prev` is the word before it, besides
    /// `Edge::memory`.
    pub(crate) fn lift_after(&self, edge: &Edge, prev: u32) -> f32 {
        let (start, end) = edge.lifts;
        self.lifts[start as usize..end as usize]
            .iter()
            .filter(|&&(before, _)| before == prev)
            .map(|&(_, lift)| lift)
            .sum()
    }

    /// The lattice as a graph over letter positions, for a search of the whole buffer. The
    /// words spelled in full go from their first letter to where the next word starts; the
    /// completions, if `completed` is given, go to that node. Arcs are in ascending order of
    /// `from`, and those of words spelled in full keep their order among themselves.
    pub(crate) fn arcs(&self, completed: Option<u32>) -> Vec<Arc> {
        let whole = (0u32..)
            .zip(&self.edges[..self.whole])
            .map(|(at, edge)| Arc {
                from: u32::from(edge.start),
                to: u32::from(edge.next),
                edge: at,
            });
        let Some(completed) = completed else {
            return whole.collect();
        };
        let mut rest = (self.whole as u32..)
            .zip(&self.edges[self.whole..])
            .map(|(at, edge)| Arc {
                from: u32::from(edge.start),
                to: completed,
                edge: at,
            })
            .collect::<Vec<Arc>>();
        rest.sort_by_key(|arc| arc.from);
        let mut arcs = Vec::with_capacity(self.edges.len());
        let mut rest = rest.into_iter().peekable();
        for arc in whole {
            while let Some(done) = rest.next_if(|done| done.from < arc.from) {
                arcs.push(done);
            }
            arcs.push(arc);
        }
        arcs.extend(rest);
        arcs
    }
}

/// The walk from one starting letter.
struct Walk<'a> {
    sounds: &'a SoundIndex,
    /// For each letter, the syllables that could start there, in ascending order.
    spellings: &'a [Vec<Spelling>],
    /// The buffer, for the tone typed where a syllable ends, and the lexicon, for the tones
    /// of a reading. `None` when the buffer holds no tone digit: nothing is then asked.
    toned: Option<(&'a Buffer, &'a crate::lexicon::Lexicon)>,
    start: u8,
    steps: usize,
    found: Vec<Edge>,
    /// The places reached within [`MAX_BEGUN`] letters of the end, for completions.
    begun: Vec<Begun>,
    /// `Lattice::typed`, which the places point into.
    typed: &'a mut Vec<Typed>,
}

impl Walk<'_> {
    /// Notes a place reached at `next`, if the letters left after it are few enough to be
    /// the beginning of one syllable and the word would have at least
    /// [`COMPLETION_TYPED`] letters typed.
    fn reached(&mut self, node: SoundNode, next: u8, spelling: f32, depth: u8, typed: Typed) {
        let letters = self.spellings.len();
        let next_at = usize::from(next);
        if letters - next_at <= MAX_BEGUN && letters - usize::from(self.start) >= COMPLETION_TYPED {
            let typed = match typed.is_empty() {
                true => 0,
                false => match self.typed.iter().rposition(|known| *known == typed) {
                    Some(at) => at as u32,
                    None => {
                        self.typed.push(typed);
                        (self.typed.len() - 1) as u32
                    }
                },
            };
            self.begun.push(Begun {
                node,
                start: self.start,
                next,
                depth,
                spelling,
                typed,
            });
        }
    }

    /// Follows every syllable that both starts at `letter` and continues `node`, recording
    /// the words reached. Both lists are in ascending order of syllable, so they are matched
    /// in one pass, jumping over the stretches only one of them has. `typed` holds the tones
    /// typed after the `depth` syllables that lead to `node`.
    fn follow(&mut self, node: SoundNode, letter: usize, spelling: f32, depth: u8, typed: Typed) {
        let (sounds, spellings) = (self.sounds, self.spellings);
        let wanted = &spellings[letter];
        let children = sounds.children(node);
        let (mut child, mut want) = (0, 0);
        while child < children.len() && want < wanted.len() {
            let syl = wanted[want].syl;
            if children[child] < syl {
                child += children[child..].partition_point(|&other| other < syl);
                continue;
            }
            if children[child] > syl {
                let other = children[child];
                want += wanted[want..].partition_point(|spelled| spelled.syl < other);
                continue;
            }
            let reached = sounds.child(node, child);
            while want < wanted.len() && wanted[want].syl == syl {
                if self.steps == STEPS_PER_START {
                    return;
                }
                self.steps += 1;
                let spelled = wanted[want];
                let cost = spelling + spelled.cost;
                // The digit of a syllable is typed where the next one starts: after its last
                // letter, or before the final it shares (`wa0nee`).
                let typed = match self.toned {
                    Some((buffer, _)) => {
                        typed.with(usize::from(depth), buffer.tone(usize::from(spelled.next)))
                    }
                    None => typed,
                };
                for sounding in sounds.soundings(reached) {
                    let misses = match self.toned {
                        Some((_, lexicon)) => typed.misses(lexicon.reading_tones(sounding.reading)),
                        None => 0,
                    };
                    self.found.push(Edge {
                        word: sounding.word.0,
                        reading: sounding.reading,
                        start: self.start,
                        stop: spelled.stop,
                        next: spelled.next,
                        spelling: cost,
                        penalty: sounding.penalty,
                        misses,
                        memory: 0.0,
                        lifts: (0, 0),
                        fixed: 0.0,
                    });
                }
                self.reached(reached, spelled.next, cost, depth + 1, typed);
                if usize::from(spelled.next) < spellings.len() {
                    self.follow(reached, usize::from(spelled.next), cost, depth + 1, typed);
                }
                want += 1;
            }
            child += 1;
        }
    }
}

impl Decoder<'_> {
    /// Builds the lattice for a buffer. With `capped`, at most [`WORDS_PER_SPAN`] words are
    /// kept for any one stretch of letters; without, every word is, so that a path the search
    /// would not consider can still be costed.
    pub(crate) fn lattice(&self, buffer: &Buffer, capped: bool) -> Lattice {
        let letters = buffer.len();
        let mut spellings = vec![Vec::new(); letters];
        for (letter, spelled) in spellings.iter_mut().enumerate() {
            self.table.syllables(buffer, letter, spelled);
        }

        let mut lattice = Lattice {
            edges: Vec::new(),
            whole: 0,
            begun: Vec::new(),
            typed: Vec::from([Typed::default()]),
            lifts: Vec::new(),
            first: Vec::with_capacity(letters + 2),
        };
        let toned = buffer.has_tones().then_some((buffer, self.lexicon));
        let tone_cost = tone_cost(self.weights);
        let mut starts_a_word = vec![false; letters + 1];
        starts_a_word[0] = true;
        for start in 0..letters {
            lattice.first.push(lattice.edges.len() as u32);
            if !starts_a_word[start] {
                continue;
            }
            let mut walk = Walk {
                sounds: self.lexicon.sounds(),
                spellings: &spellings,
                toned,
                start: start as u8,
                steps: 0,
                found: Vec::new(),
                begun: Vec::new(),
                typed: &mut lattice.typed,
            };
            let root = self.lexicon.sounds().root();
            walk.reached(root, start as u8, 0.0, 0, Typed::default());
            walk.follow(root, start, 0.0, 0, Typed::default());
            lattice.begun.append(&mut walk.begun);
            let mut found = walk.found;

            // One edge for each word over each stretch: its cheapest reading and spelling.
            for edge in &mut found {
                edge.fixed = self.weights.spelling_weight * edge.spelling
                    + self.weights.penalty_weight * edge.penalty
                    + self.weights.word_cost;
                if edge.misses > 0 {
                    edge.fixed += tone_cost * f32::from(edge.misses);
                }
            }
            if !tone_cost.is_finite() {
                found.retain(|edge| edge.misses == 0);
            }
            found.sort_unstable_by(|a, b| {
                (a.stop, a.next, a.word)
                    .cmp(&(b.stop, b.next, b.word))
                    .then(a.fixed.total_cmp(&b.fixed))
                    .then(a.reading.cmp(&b.reading))
            });
            found.dedup_by_key(|edge| (edge.stop, edge.next, edge.word));

            for same_letters in found.chunk_by_mut(|a, b| a.stop == b.stop) {
                self.remember(buffer, same_letters, &mut lattice.lifts);
            }
            let first = lattice.edges.len();
            for same_stretch in found.chunk_by_mut(|a, b| (a.stop, a.next) == (b.stop, b.next)) {
                let kept = if capped {
                    let likeliest = |edge: &Edge| self.costs.alone(edge.word) + edge.fixed;
                    same_stretch.sort_by(|a, b| {
                        likeliest(a)
                            .total_cmp(&likeliest(b))
                            .then(a.word.cmp(&b.word))
                    });
                    &same_stretch[..same_stretch.len().min(WORDS_PER_SPAN)]
                } else {
                    &same_stretch[..]
                };
                lattice.edges.extend_from_slice(kept);
            }
            if capped && lattice.edges.len() - first > EDGES_PER_START {
                // Words of different lengths are compared by their cost for each letter.
                let each_letter = |edge: &Edge| {
                    (self.costs.alone(edge.word) + edge.fixed) / f32::from(edge.stop - edge.start)
                };
                lattice.edges[first..].sort_by(|a, b| {
                    each_letter(a)
                        .total_cmp(&each_letter(b))
                        .then((a.stop, a.next, a.word).cmp(&(b.stop, b.next, b.word)))
                });
                lattice.edges.truncate(first + EDGES_PER_START);
            }
            for edge in &lattice.edges[first..] {
                starts_a_word[usize::from(edge.next)] = true;
            }
        }
        let end = lattice.edges.len() as u32;
        lattice.first.resize(letters + 2, end);
        lattice.whole = lattice.edges.len();
        lattice
    }

    /// Applies the user's memory to the edges that spell one stretch of letters: each word
    /// remembered for exactly these letters is made cheaper by its lift, on every edge it has
    /// here, so a word whose last consonant is shared keeps the cost of sharing it. A lift
    /// that holds only after one word goes to `lifts` for the search to apply. An edge that
    /// contradicts a typed tone gets nothing.
    pub(crate) fn remember(
        &self,
        buffer: &Buffer,
        edges: &mut [Edge],
        lifts: &mut Vec<(u32, f32)>,
    ) {
        let Some(first) = edges.first() else {
            return;
        };
        let letters = &buffer.letters()[usize::from(first.start)..usize::from(first.stop)];
        let picks = self.memory.picks(letters);
        if picks.is_empty() {
            return;
        }
        for edge in edges.iter_mut().filter(|edge| edge.misses == 0) {
            let text = self.lexicon.text(crate::lexicon::WordId(edge.word));
            let start = lifts.len() as u32;
            for pick in picks.iter().filter(|pick| pick.text == text) {
                if pick.before.is_empty() {
                    edge.memory += pick.lift();
                } else if let Some(before) = self.lexicon.find(&pick.before) {
                    lifts.push((before.0, pick.lift()));
                }
            }
            edge.lifts = (start, lifts.len() as u32);
            edge.fixed -= edge.memory;
        }
    }
}
