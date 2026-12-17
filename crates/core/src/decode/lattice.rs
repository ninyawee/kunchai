//! The lattice: every lexicon word that the letters from each position could spell.
//!
//! From each position a word can start at, the sound index is walked one syllable at a time
//! with the syllables the letters there could spell. Each word passed on the way is an edge.

use super::search::Arc;
use super::{Decoder, EDGES_PER_START, STEPS_PER_START, WORDS_PER_SPAN};
use crate::latin::{Buffer, Spelling};
use crate::lexicon::{SoundIndex, SoundNode};
use crate::prelude::*;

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
    /// What the user's memory takes off whatever the word before.
    pub memory: f32,
    /// Where this edge's lifts that hold only after one word start and end in
    /// `Lattice::lifts`.
    pub lifts: (u32, u32),
    /// What the edge adds to a path whatever comes before it: weighted spelling and penalty,
    /// the cost per word, less `memory`.
    pub fixed: f32,
}

/// Every edge, ordered by `start`.
pub(crate) struct Lattice {
    pub edges: Vec<Edge>,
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

    /// The lattice as a graph over letter positions, for a search of the whole buffer.
    pub(crate) fn arcs(&self) -> Vec<Arc> {
        (0u32..)
            .zip(&self.edges)
            .map(|(at, edge)| Arc {
                from: u32::from(edge.start),
                to: u32::from(edge.next),
                edge: at,
            })
            .collect()
    }
}

/// The walk from one starting letter.
struct Walk<'a> {
    sounds: &'a SoundIndex,
    /// For each letter, the syllables that could start there, in ascending order.
    spellings: &'a [Vec<Spelling>],
    start: u8,
    steps: usize,
    found: Vec<Edge>,
}

impl Walk<'_> {
    /// Follows every syllable that both starts at `letter` and continues `node`, recording
    /// the words reached. Both lists are in ascending order of syllable, so they are matched
    /// in one pass, jumping over the stretches only one of them has.
    fn follow(&mut self, node: SoundNode, letter: usize, spelling: f32) {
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
                for sounding in sounds.soundings(reached) {
                    self.found.push(Edge {
                        word: sounding.word.0,
                        reading: sounding.reading,
                        start: self.start,
                        stop: spelled.stop,
                        next: spelled.next,
                        spelling: cost,
                        penalty: sounding.penalty,
                        memory: 0.0,
                        lifts: (0, 0),
                        fixed: 0.0,
                    });
                }
                if usize::from(spelled.next) < spellings.len() {
                    self.follow(reached, usize::from(spelled.next), cost);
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
            lifts: Vec::new(),
            first: Vec::with_capacity(letters + 2),
        };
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
                start: start as u8,
                steps: 0,
                found: Vec::new(),
            };
            walk.follow(self.lexicon.sounds().root(), start, 0.0);
            let mut found = walk.found;

            // One edge for each word over each stretch: its cheapest reading and spelling.
            for edge in &mut found {
                edge.fixed = self.weights.spelling_weight * edge.spelling
                    + self.weights.penalty_weight * edge.penalty
                    + self.weights.word_cost;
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
        lattice
    }

    /// Applies the user's memory to the edges that spell one stretch of letters: each word
    /// remembered for exactly these letters is made cheaper by its lift, on every edge it has
    /// here, so a word whose last consonant is shared keeps the cost of sharing it. A lift
    /// that holds only after one word goes to `lifts` for the search to apply.
    fn remember(&self, buffer: &Buffer, edges: &mut [Edge], lifts: &mut Vec<(u32, f32)>) {
        let Some(first) = edges.first() else {
            return;
        };
        let letters = &buffer.letters()[usize::from(first.start)..usize::from(first.stop)];
        let picks = self.memory.picks(letters);
        if picks.is_empty() {
            return;
        }
        for edge in edges.iter_mut() {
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
