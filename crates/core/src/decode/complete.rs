//! Completions: words the user has begun to type and not finished, read at the end of the
//! buffer.
//!
//! The lattice notes every place a walk through the sound index reached within a syllable's
//! beginning of the end of the buffer (`Lattice::begun`). From each, the letters left over
//! must begin some spelling of the syllable that comes next under that place, and the
//! likeliest words below that syllable (`Costs::below`) become completion edges: they start
//! where the walk started and end the buffer. The search reaches them by arcs to a node of
//! their own, so the readings that spell every word in full are found exactly as before.
//!
//! The begun part holds no tone digit (`SpellingTable::begun`). The syllables typed in full
//! before it keep theirs: a completion pays the tone cost for each of them it says with
//! another tone, and the user's memory then does not help it.

use super::lattice::{Edge, Lattice, Typed};
use super::{COMPLETIONS_PER_START, Decoder, completes, tone_cost};
use crate::latin::{Begun as Beginning, Buffer, MAX_BEGUN};
use crate::lexicon::SoundNode;
use crate::prelude::*;

impl Decoder<'_> {
    /// Adds to the lattice, after its words spelled in full, the completions of the buffer:
    /// at most [`COMPLETIONS_PER_START`] for each starting letter, the cheapest on their
    /// own, besides any word the user's memory holds for those letters.
    pub(crate) fn complete(&self, buffer: &Buffer, lattice: &mut Lattice) {
        let mut begun = core::mem::take(&mut lattice.begun);
        if !completes(self.weights) || begun.is_empty() {
            return;
        }
        let letters = buffer.len();
        let sounds = self.lexicon.sounds();
        // Each place once, with its cheapest spelling.
        begun.sort_unstable_by(|a, b| {
            (a.start, a.next, a.node.number(), a.typed)
                .cmp(&(b.start, b.next, b.node.number(), b.typed))
                .then(a.spelling.total_cmp(&b.spelling))
        });
        begun.dedup_by_key(|place| (place.start, place.next, place.node, place.typed));
        let tone_cost = tone_cost(self.weights);

        // What the letters from each position to the end could begin, worked out once.
        let mut beginnings: Vec<Option<Beginning>> = Vec::with_capacity(MAX_BEGUN + 1);
        for left in 0..=MAX_BEGUN.min(letters) {
            beginnings.push(self.table.begun(buffer, letters - left));
        }
        let beginning = |next: u8| {
            let left = letters - usize::from(next);
            beginnings.get(left).and_then(Option::as_ref)
        };

        let mut found: Vec<Edge> = Vec::new();
        for same_start in begun.chunk_by(|a, b| a.start == b.start) {
            let start = same_start[0].start;
            found.clear();
            let mut add = |word: u32,
                           reading: u32,
                           penalty: f32,
                           spelling: f32,
                           untyped: usize,
                           misses: u8| {
                let mut fixed = self.weights.spelling_weight * spelling
                    + self.weights.penalty_weight * penalty
                    + self.weights.word_cost
                    + self.weights.complete_cost
                    + self.weights.complete_syllable_cost * untyped as f32;
                if misses > 0 {
                    if !tone_cost.is_finite() {
                        return;
                    }
                    fixed += tone_cost * f32::from(misses);
                }
                found.push(Edge {
                    word,
                    reading,
                    start,
                    stop: letters as u8,
                    next: letters as u8,
                    spelling,
                    penalty,
                    misses,
                    memory: 0.0,
                    lifts: (0, 0),
                    fixed,
                });
            };
            for place in same_start {
                let Some(begins) = beginning(place.next) else {
                    continue;
                };
                let typed = lattice.typed[place.typed as usize];
                let children = sounds.children(place.node);
                // Children are in order of syllable, and so of first consonant: only the
                // stretches of the first consonants the letters could begin are tried.
                let stretches: Vec<(usize, usize)> = match begins.onsets() {
                    None => Vec::from([(0, children.len())]),
                    Some(onsets) => (onsets.into_iter())
                        .map(|onset| {
                            let low = children.partition_point(|syl| syl.onset() < onset);
                            let high = children.partition_point(|syl| syl.onset() <= onset);
                            (low, high)
                        })
                        .collect(),
                };
                for at in stretches.into_iter().flat_map(|(low, high)| low..high) {
                    let Some(partial) = begins.cost(self.table, children[at]) else {
                        continue;
                    };
                    let child = sounds.child(place.node, at);
                    for &sounding in self.costs.below(child) {
                        let sounding = sounds.sounding(sounding);
                        let syllables = self.lexicon.reading_syls(sounding.reading).len();
                        add(
                            sounding.word.0,
                            sounding.reading,
                            sounding.penalty,
                            place.spelling + partial,
                            syllables - usize::from(place.depth),
                            self.fewest_misses(sounding.word, sounding.reading, typed),
                        );
                    }
                }
            }
            // A word the user picked for these letters is offered whenever they begin it,
            // however unlikely it is on its own.
            let typed = &buffer.letters()[usize::from(start)..];
            let mut held: Vec<u32> = Vec::new();
            for pick in self.memory.picks(typed) {
                let Some(word) = self.lexicon.find(&pick.text) else {
                    continue;
                };
                held.push(word.0);
                for reading in self.lexicon.reading_numbers(word) {
                    let syls = self.lexicon.reading_syls(reading);
                    for place in same_start {
                        let depth = usize::from(place.depth);
                        let Some(begins) = beginning(place.next) else {
                            continue;
                        };
                        if syls.len() <= depth || !self.leads_to(&syls[..depth], place.node) {
                            continue;
                        }
                        let Some(partial) = begins.cost(self.table, syls[depth]) else {
                            continue;
                        };
                        add(
                            word.0,
                            reading,
                            self.lexicon.reading_penalty(reading),
                            place.spelling + partial,
                            syls.len() - depth,
                            lattice.typed[place.typed as usize]
                                .misses(self.lexicon.reading_tones(reading)),
                        );
                    }
                }
            }

            // A word these letters already spell to its end is a reading, not a completion.
            let spelled = lattice.starting_at(usize::from(start));
            found.retain(|edge| {
                !(spelled.iter())
                    .any(|whole| whole.word == edge.word && usize::from(whole.stop) == letters)
            });
            // One edge for each word: its cheapest way.
            found.sort_unstable_by(|a, b| {
                (a.word.cmp(&b.word))
                    .then(a.fixed.total_cmp(&b.fixed))
                    .then(a.reading.cmp(&b.reading))
            });
            found.dedup_by_key(|edge| edge.word);
            self.remember(buffer, &mut found, &mut lattice.lifts);
            let remembered = |edge: &Edge| edge.misses == 0 && held.contains(&edge.word);
            let likeliest = |edge: &Edge| self.costs.alone(edge.word) + edge.fixed;
            found.sort_by(|a, b| {
                (remembered(b).cmp(&remembered(a)))
                    .then(likeliest(a).total_cmp(&likeliest(b)))
                    .then(a.word.cmp(&b.word))
            });
            let kept = found.iter().filter(|edge| remembered(edge)).count();
            found.truncate(kept.max(COMPLETIONS_PER_START));
            lattice.edges.extend_from_slice(&found);
        }
    }

    /// The fewest syllables any way of saying `reading`'s syllables has with another tone
    /// than `typed`: `Costs::below` lists a word once, under one of the readings that say
    /// the same syllables with other tones, and the one that agrees best is meant.
    fn fewest_misses(&self, word: crate::lexicon::WordId, reading: u32, typed: Typed) -> u8 {
        if typed.is_empty() {
            return 0;
        }
        let syls = self.lexicon.reading_syls(reading);
        (self.lexicon.reading_numbers(word))
            .filter(|&other| self.lexicon.reading_syls(other) == syls)
            .map(|other| typed.misses(self.lexicon.reading_tones(other)))
            .min()
            .unwrap_or(0)
    }

    /// Whether these syllables lead from the root of the sound index to `node`.
    fn leads_to(&self, syls: &[crate::phon::Syl], node: SoundNode) -> bool {
        let sounds = self.lexicon.sounds();
        let reached = (syls.iter()).try_fold(sounds.root(), |at, &syl| sounds.find(at, syl));
        reached == Some(node)
    }
}
