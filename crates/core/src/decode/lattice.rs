//! The lattice: every lexicon word that the letters from each position could spell.
//!
//! From each position a word can start at, the sound index is walked one syllable at a time
//! with the syllables the letters there could spell. Each word passed on the way is an edge.

use super::search::Arc;
use super::{Decoder, EDGES_PER_START, STEPS_PER_START, WORDS_PER_SPAN};
use crate::latin::{Buffer, Spelling};
use crate::lexicon::{SoundIndex, SoundNode};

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
    /// What the user's memory takes off.
    pub memory: f32,
    /// What the edge adds to a path whatever comes before it: weighted spelling and penalty,
    /// the cost per word, less `memory`.
    pub fixed: f32,
}

/// Every edge, ordered by `start`.
pub(crate) struct Lattice {
    pub edges: Vec<Edge>,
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

    /// For each letter position and the end of the buffer: whether some path of edges leads
    /// from there to the end.
    pub(crate) fn finishes(&self) -> Vec<bool> {
        let letters = self.first.len() - 2;
        let mut finishes = vec![false; letters + 1];
        finishes[letters] = true;
        for letter in (0..letters).rev() {
            finishes[letter] = self
                .starting_at(letter)
                .iter()
                .any(|edge| finishes[usize::from(edge.next)]);
        }
        finishes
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
                self.remember(buffer, same_letters);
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

    /// Applies the user's memory to the edges that spell one stretch of letters. Each word
    /// picked most for exactly these letters that is behind the best word not so picked is
    /// made cheaper, until it is `Weights::memory_margin` ahead of that word. A single pick
    /// moves it `Weights::memory_once` of the way. A picked word that is ahead already is
    /// left alone, so accepting the usual reading never changes a ranking.
    fn remember(&self, buffer: &Buffer, edges: &mut [Edge]) {
        let Some(first) = edges.first() else {
            return;
        };
        let letters = &buffer.letters()[usize::from(first.start)..usize::from(first.stop)];
        let picks = self.memory.picks(letters);
        let Some(most) = picks.iter().map(|pick| pick.count).max() else {
            return;
        };
        let picked: Vec<u32> = picks
            .iter()
            .filter(|pick| pick.count == most)
            .filter_map(|pick| self.lexicon.find(&pick.text))
            .map(|word| word.0)
            .collect();
        let likelihood = |edge: &Edge| self.costs.alone(edge.word) + edge.fixed;
        let best_other = edges
            .iter()
            .filter(|edge| !picked.contains(&edge.word))
            .map(likelihood)
            .fold(f32::INFINITY, f32::min);
        if !best_other.is_finite() {
            return;
        }
        let part = if most >= 2 {
            1.0
        } else {
            self.weights.memory_once.clamp(0.0, 1.0)
        };
        for edge in edges.iter_mut() {
            let behind = likelihood(edge) - best_other;
            if behind > 0.0 && picked.contains(&edge.word) {
                let wanted = PICKED_SPREAD * behind - self.weights.memory_margin;
                edge.memory = (behind - wanted) * part;
                edge.fixed -= edge.memory;
            }
        }
    }
}

/// Picked words that memory moves ahead keep their order among themselves: each keeps this
/// part of the distance it was behind by.
const PICKED_SPREAD: f32 = 0.01;
