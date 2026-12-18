//! Ranking: which paths of lexicon words a Latin buffer could mean, and what each costs.
//! See docs/spec.md, "Decoder".
//!
//! A conversion has three steps. `lattice` finds every lexicon word the letters from each
//! position could spell. `search` finds the cheapest paths of those words across the buffer,
//! keeping the word before in its state so that word pairs count. This file turns the paths
//! into candidates, and owns the costs: the weights, and the cost of a word given the word
//! before it.
//!
//! Every cost is a negative natural-log probability, or is scaled to trade against one.

use crate::num;
use crate::prelude::*;
mod complete;
mod lattice;
mod search;

use crate::convert::{Candidate, CandidateWord, Conversion, LeftContext};
use crate::latin::{Buffer, SpellingTable};
use crate::lexicon::{Lexicon, WordId};
use crate::memory::UserMemory;
use crate::phon::{Syl, Tone};
use core::ops::Range;
use lattice::{Edge, Lattice};
use search::{Arc, Found};

/// The most readings of the whole buffer a conversion offers.
pub const FULL_LIMIT: usize = 5;

/// The most completions a conversion offers: readings of the whole buffer whose last word
/// is not typed to its end.
pub const COMPLETION_LIMIT: usize = 5;

/// The fewest letters of a word that must be typed before it is offered completed.
pub const COMPLETION_TYPED: usize = 2;

/// Search bound: of the words that complete from one starting letter, only this many enter
/// the search, those that cost least on their own (a word the user's memory holds for those
/// letters always does).
pub const COMPLETIONS_PER_START: usize = 24;

/// How many of the likeliest words below each node of the sound index are kept, for
/// completing a word from what was typed of it.
pub const COMPLETION_WORDS: usize = 4;

/// Letters that a word's spelling can end in but that can also start the next word: a
/// silent `h` (`mah` for มา) and the `r` of `ar`, `or`, `er`, `ur` (`kor` for ขอ). A word
/// offered as the first of the buffer at two lengths that differ by one of these, both
/// leaving a readable rest, is offered at the shorter, so the letter goes to the next word;
/// unless the first reading of the whole buffer begins with the word at the longer length
/// (`gorarai`, ก็ อะไร), whose first word must leave what that reading leaves.
const STARTS_THE_NEXT_WORD: &[u8] = b"hr";

/// The most one-word readings of the buffer's start a conversion offers.
pub const PREFIX_LIMIT: usize = 12;

/// Search bound: at each position, only this many different last words stay in the search,
/// the ones with the cheapest path so far.
pub const BEAM_WORDS: usize = 48;

/// Search bound: for each position and last word, this many cheapest paths are kept. It is
/// one more than [`FULL_LIMIT`], so that five readings that all end in the same word are
/// found even when one of them comes twice, split into words in two ways.
pub const PATHS_PER_WORD: usize = 6;

/// Search bound: of the words that spell exactly the same letters, only this many enter the
/// search, the likeliest ones. A conversion lists at most seventeen readings of one stretch
/// ([`FULL_LIMIT`] and [`PREFIX_LIMIT`]), so the rest would not be shown.
pub const WORDS_PER_SPAN: usize = 32;

/// Search bound: at most this many words in all may start at one letter. Past it, the words
/// that cost most for each letter they cover are left out.
pub const EDGES_PER_START: usize = 256;

/// Search bound: from one starting letter, the walk through the sound index takes at most
/// this many steps (one syllable matched). A buffer built to match everything stops here.
pub const STEPS_PER_START: usize = 2048;

/// Everything the ranking can be tuned by. Costs are in nats: 1.0 makes a reading 2.7 times
/// less likely, 2.3 ten times.
#[derive(Clone, PartialEq, Debug)]
pub struct Weights {
    /// How much of a word's probability comes from casual text (chat, social posts) and how
    /// much from formal text, from 0 (formal only) to 1 (casual only). The two registers'
    /// probabilities are blended, not their counts, so the smaller corpus is not drowned.
    /// A register with no counts at all is left out, whatever this says.
    pub casual_share: f32,
    /// Added to every word's count in each register before it becomes a probability, so that
    /// a word no corpus has seen is unlikely and not impossible.
    pub count_floor: f32,
    /// Added when the word was not seen after the word before it, and its own count is used
    /// in place of the pair's.
    pub backoff_cost: f32,
    /// Added once for every word of a path, so that one long word beats the same sounds
    /// split into fragments.
    pub word_cost: f32,
    /// Multiplies the spelling cost of each syllable (the costs in `latin::table`).
    pub spelling_weight: f32,
    /// Multiplies the penalty the lexicon gives a reading that is not the word's usual one.
    pub penalty_weight: f32,
    /// Multiplies the cost of a sentence ending after the buffer's last word. Below 1 because
    /// a buffer often ends in the middle of a sentence; 0 turns the score off.
    pub end_weight: f32,
    /// How far ahead of the reading in its way a reading the user picked is put: the words
    /// that tell them apart are lifted, between them, by what the pick cost more plus this.
    pub memory_margin: f32,
    /// The part of that lift words never picked before get on a first pick while the
    /// engine's own first choice still leads, from 0 to 1. A second pick lifts them until
    /// the pick leads.
    pub memory_once: f32,
    /// Added once to a completion: a reading whose last word is not typed to its end. Not a
    /// number, or infinite, turns completions off.
    pub complete_cost: f32,
    /// Added to a completion for each syllable of its last word not typed in full.
    pub complete_syllable_cost: f32,
    /// Added to a word for each of its syllables that has a tone digit typed after it and is
    /// said with another tone. Nothing is added for a syllable with no digit or with the
    /// right one. Not a number, or below zero, counts as zero; infinite leaves out every word
    /// that contradicts a typed tone.
    pub tone_cost: f32,
}

impl Default for Weights {
    fn default() -> Weights {
        Weights {
            casual_share: 0.5,
            count_floor: 0.5,
            backoff_cost: 1.0,
            word_cost: 1.0,
            spelling_weight: 1.5,
            penalty_weight: 1.0,
            end_weight: 0.7,
            memory_margin: 1.0,
            memory_once: 0.5,
            complete_cost: 4.0,
            complete_syllable_cost: 1.25,
            tone_cost: 7.0,
        }
    }
}

/// `Weights::tone_cost` as the decoder uses it: zero when it is not a number or below zero.
pub(crate) fn tone_cost(weights: &Weights) -> f32 {
    match weights.tone_cost {
        cost if cost.is_nan() || cost < 0.0 => 0.0,
        cost => cost,
    }
}

/// Whether the weights let completions be offered at all.
pub(crate) fn completes(weights: &Weights) -> bool {
    weights.complete_cost.is_finite() && weights.complete_syllable_cost.is_finite()
}

/// One register's part in a blended probability.
#[derive(Clone, Copy, Default)]
struct Register {
    /// Its share of the blend; 0 when the register has no counts.
    share: f32,
    /// One over the number its floored counts are divided by.
    scale: f32,
}

/// What follows from a lexicon and a set of weights and is worth working out once: each
/// word's cost on its own, and the numbers a pair's cost is made from.
pub(crate) struct Costs {
    /// For each word and then the sentence boundary: the cost of meeting it with no word
    /// known before it.
    alone: Vec<f32>,
    formal: Register,
    casual: Register,
    floor: f32,
    /// The probability factor that `Weights::backoff_cost` stands for.
    backoff: f32,
    backoff_cost: f32,
    end_weight: f32,
    /// For each node of the sound index, up to [`COMPLETION_WORDS`] words said with
    /// syllables that start with the ones leading to it, as places in `SoundIndex::sounding`:
    /// the likeliest first, each word once. Empty when completions are off.
    below: Vec<[u32; COMPLETION_WORDS]>,
    /// How many of each node's `below` are filled.
    below_len: Vec<u8>,
}

/// The id used for "the word before is not known".
pub(crate) const NO_CONTEXT: u32 = u32::MAX;

impl Costs {
    pub(crate) fn new(lexicon: &Lexicon, weights: &Weights) -> Costs {
        let floor = weights.count_floor.max(0.0);
        let kinds = lexicon.len() as f32 + 1.0;
        let (totals, sentences) = (lexicon.totals(), lexicon.sentences());
        let register = |tokens: u64, sentences: u64| {
            let seen = tokens as f32 + sentences as f32;
            let scale = 1.0 / (seen + floor * kinds).max(f32::MIN_POSITIVE);
            (seen > 0.0, scale)
        };
        let (has_formal, formal_scale) = register(totals.formal, sentences.formal);
        let (has_casual, casual_scale) = register(totals.casual, sentences.casual);
        let casual_share = match (has_formal, has_casual) {
            (true, true) => weights.casual_share.clamp(0.0, 1.0),
            (false, true) => 1.0,
            (true, false) => 0.0,
            // No counts anywhere: every word is as likely as every other.
            (false, false) => 0.5,
        };
        let mut costs = Costs {
            alone: Vec::new(),
            formal: Register {
                share: 1.0 - casual_share,
                scale: formal_scale,
            },
            casual: Register {
                share: casual_share,
                scale: casual_scale,
            },
            floor,
            backoff: num::exp(-weights.backoff_cost),
            backoff_cost: weights.backoff_cost,
            end_weight: weights.end_weight,
            below: Vec::new(),
            below_len: Vec::new(),
        };
        costs.alone = (0..=lexicon.boundary())
            .map(|word| {
                let (formal, casual) = costs.shares_alone(lexicon, word);
                -num::ln((formal + casual).max(f32::MIN_POSITIVE))
            })
            .collect();
        if completes(weights) {
            costs.find_below(lexicon, weights);
        }
        costs
    }

    /// Fills `below`: for each node, the likeliest words under it, by their cost alone, the
    /// weighted penalty of the reading and the completion cost of each of its syllables
    /// (fewer are typed the deeper the node, but that is the same for every word under it).
    /// Children are numbered after their parent, so nodes are filled from the last.
    fn find_below(&mut self, lexicon: &Lexicon, weights: &Weights) {
        let sounds = lexicon.sounds();
        let nodes = sounds.len();
        let cost = |at: u32| {
            let sounding = sounds.sounding(at);
            let syllables = lexicon.reading_syls(sounding.reading).len() as f32;
            self.alone(sounding.word.0)
                + weights.penalty_weight * sounding.penalty
                + weights.complete_syllable_cost * syllables
        };
        let mut below = vec![[0u32; COMPLETION_WORDS]; nodes];
        let mut below_len = vec![0u8; nodes];
        let mut here: Vec<(f32, u32, u32)> = Vec::new();
        for number in (0..nodes).rev() {
            let Some(node) = sounds.node(number) else {
                continue;
            };
            here.clear();
            for at in sounds.sounding_range(node) {
                here.push((cost(at), sounds.sounding(at).word.0, at));
            }
            for child in 0..sounds.children(node).len() {
                let child = sounds.child(node, child).number();
                for &at in &below[child][..usize::from(below_len[child])] {
                    here.push((cost(at), sounds.sounding(at).word.0, at));
                }
            }
            here.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
            let mut kept = 0;
            for &(_, word, at) in &here {
                if kept == COMPLETION_WORDS {
                    break;
                }
                let taken = &below[number][..kept];
                if taken
                    .iter()
                    .any(|&other| sounds.sounding(other).word.0 == word)
                {
                    continue;
                }
                below[number][kept] = at;
                kept += 1;
            }
            below_len[number] = kept as u8;
        }
        self.below = below;
        self.below_len = below_len;
    }

    /// The likeliest words under a node of the sound index: see `below`.
    pub(crate) fn below(&self, node: crate::lexicon::SoundNode) -> &[u32] {
        let number = node.number();
        match self.below.get(number) {
            Some(list) => &list[..usize::from(self.below_len[number])],
            None => &[],
        }
    }

    /// Each register's share of the probability of a word on its own.
    fn shares_alone(&self, lexicon: &Lexicon, word: u32) -> (f32, f32) {
        let counts = lexicon.counts_by_id(word);
        (
            self.formal.share * (counts.formal as f32 + self.floor) * self.formal.scale,
            self.casual.share * (counts.casual as f32 + self.floor) * self.casual.scale,
        )
    }

    /// The cost of a word with no word known before it.
    pub(crate) fn alone(&self, word: u32) -> f32 {
        self.alone[word as usize]
    }

    /// The cost of `word` after `prev`, and whether the pair was seen. Either may be the
    /// lexicon's boundary id; `prev` may be [`NO_CONTEXT`].
    ///
    /// A seen pair costs its count over the count of `prev`, blended over the registers; a
    /// register that did not see the pair gives the word's own probability there, marked
    /// down by the backoff. An unseen pair costs the word alone plus the backoff cost.
    pub(crate) fn given(&self, lexicon: &Lexicon, prev: u32, word: u32) -> (f32, bool) {
        if prev == NO_CONTEXT {
            return (self.alone(word), false);
        }
        let Some(pair) = lexicon.pair_by_id(prev, word) else {
            return (self.alone(word) + self.backoff_cost, false);
        };
        let context = lexicon.context(prev);
        let (formal_alone, casual_alone) = self.shares_alone(lexicon, word);
        let part = |share: f32, pair: u32, context: u32, alone: f32| {
            if pair > 0 && context > 0 {
                share * (pair as f32 / context as f32).min(1.0)
            } else {
                self.backoff * alone
            }
        };
        let likely = part(self.formal.share, pair.formal, context.formal, formal_alone)
            + part(self.casual.share, pair.casual, context.casual, casual_alone);
        if likely > 0.0 {
            (-num::ln(likely), true)
        } else {
            (self.alone(word) + self.backoff_cost, false)
        }
    }

    /// The cost of the buffer ending after `word`, as a weak sentence end.
    fn end(&self, lexicon: &Lexicon, word: u32) -> f32 {
        if self.end_weight == 0.0 || word == NO_CONTEXT {
            return 0.0;
        }
        self.end_weight * self.given(lexicon, word, lexicon.boundary()).0
    }
}

/// One word of a path, with every part of its cost. `count + spelling + penalty + word +
/// tone - memory` is what the word adds to the path.
#[derive(Clone, PartialEq, Debug)]
pub struct WordCost {
    pub text: String,
    /// The bytes of the buffer the word was read from.
    pub latin: Range<usize>,
    /// The reading of the word the letters matched.
    pub reading: Vec<Syl>,
    /// The tone that reading says each syllable with.
    pub tones: Vec<Tone>,
    /// For each syllable, where a tone digit for it is typed: the byte of the buffer one past
    /// its last letter, or, when it shares its final consonant with what follows, one past
    /// the letter before that consonant (`wa|nee`). Empty when the letters could not be split
    /// again into the reading's syllables.
    pub syllable_ends: Vec<usize>,
    /// True when a syllable of the word shares its final consonant with what follows it
    /// (`wanee`). Its digit is typed before that consonant (`wa0nee3`), which then closes
    /// the syllable across the digit.
    pub shares_consonant: bool,
    /// The cost of the word given the word before it, from the blended counts.
    pub count: f32,
    /// True when `count` comes from the pair's own count, false when it comes from the
    /// word's count with the backoff cost (or with no word before it at all).
    pub pair_seen: bool,
    /// The spelling cost of its syllables, weighted.
    pub spelling: f32,
    /// The reading's penalty, weighted.
    pub penalty: f32,
    /// The fixed cost per word.
    pub word: f32,
    /// The tone cost of its syllables said with another tone than the digit typed after
    /// them. Zero when the buffer holds no digits.
    pub tone: f32,
    /// What the user's memory takes off.
    pub memory: f32,
}

/// A path through the buffer with its cost taken apart, for the evaluation tooling.
#[derive(Clone, PartialEq, Debug)]
pub struct Explanation {
    pub text: String,
    pub words: Vec<WordCost>,
    /// The weighted cost of the sentence ending after the last word.
    pub end: f32,
    /// The whole path: every word's parts, and `end`.
    pub total: f32,
}

/// Everything a conversion reads. The engine owns the parts and lends them for one call.
pub(crate) struct Decoder<'a> {
    pub lexicon: &'a Lexicon,
    pub table: &'a SpellingTable,
    pub weights: &'a Weights,
    pub costs: &'a Costs,
    pub memory: &'a UserMemory,
}

impl Decoder<'_> {
    /// Ranks readings of `latin`. See `Convert::convert` and docs/spec.md, "Decoder".
    pub(crate) fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        let mut conversion = Conversion::default();
        let Some(buffer) = Buffer::parse(latin).filter(|buffer| !buffer.is_empty()) else {
            return conversion;
        };
        let prev = self.word_before(left);
        let mut lattice = self.lattice(&buffer, true);
        self.complete(&buffer, &mut lattice);

        // Completions end at a node of their own, after the last letter, so the readings
        // that end at the last letter are found exactly as without them.
        let completed = (lattice.edges.len() > lattice.whole).then_some(buffer.len() + 1);
        let found = self.search(
            &lattice,
            &lattice.arcs(completed.map(|node| node as u32)),
            buffer.len() + 2,
            (buffer.len(), completed),
            prev,
        );
        for &(cost, _, last) in &found.ends {
            if conversion.full.len() == FULL_LIMIT {
                break;
            }
            let candidate = self.candidate(&buffer, &lattice, &found.path(last), cost);
            if conversion.full.iter().all(|c| c.text != candidate.text) {
                conversion.full.push(candidate);
            }
        }
        self.put_favourite_first(&buffer, prev, &mut conversion.full);

        // Each word the buffer can start with is ranked by the best reading of the whole
        // buffer that begins with it, at the length it is read at; words that no reading of
        // the whole buffer begins with come after, by their own cost. A word offered at two
        // lengths is offered once, at its better place, except that `STARTS_THE_NEXT_WORD`
        // may move it to the shorter.
        // A word whose last consonant is typed after a tone digit and shared with the rest
        // (`wa0nee`, วัน) is no row of the start: the digit ends its syllable before that
        // consonant, which closes it only inside a reading of what follows.
        let rests = self.rest_costs(&lattice, buffer.len());
        let mut firsts: Vec<(bool, f32, usize, &Edge)> = lattice
            .starting_at(0)
            .iter()
            .filter(|edge| edge.next == edge.stop || buffer.tone(usize::from(edge.next)).is_none())
            .map(|edge| {
                let alone = self.added(&lattice, prev, edge);
                let rest = self.rest_after(&lattice, &rests, buffer.len(), edge);
                let consumed = buffer.consumed(edge.next as usize);
                match rest {
                    Some(rest) => (true, alone + rest, consumed, edge),
                    None => (false, alone, consumed, edge),
                }
            })
            .collect();
        let letters = buffer.letters().as_bytes();
        let longer_by_an_onset = |longer: &Edge, shorter: &Edge| {
            longer.word == shorter.word
                && longer.next == longer.stop
                && shorter.next == shorter.stop
                && shorter.stop + 1 == longer.stop
                && STARTS_THE_NEXT_WORD.contains(&letters[usize::from(shorter.stop)])
        };
        let readable: Vec<Edge> = firsts
            .iter()
            .filter(|first| first.0)
            .map(|first| *first.3)
            .collect();
        // The first word of the first full row keeps its length: the row that commits it
        // alone must leave what that reading leaves.
        let leads = conversion.full.first().and_then(|best| best.words.first());
        firsts.retain(|first| {
            !first.0
                || leads.is_some_and(|lead| *lead == self.candidate_word(&buffer, first.3))
                || !readable
                    .iter()
                    .any(|shorter| longer_by_an_onset(first.3, shorter))
        });
        firsts.sort_by(|a, b| {
            (b.0.cmp(&a.0))
                .then(a.1.total_cmp(&b.1))
                .then(b.2.cmp(&a.2))
                .then(a.3.word.cmp(&b.3.word))
        });
        for (_, cost, consumed, edge) in firsts {
            if conversion.prefix.len() == PREFIX_LIMIT {
                break;
            }
            let text = self.lexicon.text(WordId(edge.word));
            let shown = |c: &Candidate| c.text == text;
            if conversion.full.iter().any(shown) || conversion.prefix.iter().any(shown) {
                continue;
            }
            conversion.prefix.push(Candidate {
                text: text.to_string(),
                latin_len: consumed,
                words: vec![self.candidate_word(&buffer, edge)],
                cost,
            });
        }

        // Whether each completion listed agrees with every tone typed.
        let mut agreeing: Vec<bool> = Vec::new();
        for &(cost, _, last) in &found.completed {
            if conversion.completions.len() == COMPLETION_LIMIT {
                break;
            }
            let path = found.path(last);
            let candidate = self.candidate(&buffer, &lattice, &path, cost);
            let shown = |c: &Candidate| c.text == candidate.text;
            let rows = (conversion.full.iter())
                .chain(&conversion.prefix)
                .chain(&conversion.completions);
            // One row for each completed word: the same word after other first words would
            // fill the rows with one guess.
            let completed = |c: &Candidate| c.words.last().map(|word| word.text.clone());
            let again =
                (conversion.completions.iter()).any(|c| completed(c) == completed(&candidate));
            if !rows.clone().any(shown) && !again {
                conversion.completions.push(candidate);
                agreeing.push((path.iter()).all(|&at| lattice.edges[at as usize].misses == 0));
            }
        }
        self.put_settled_first(latin, left, &agreeing, &mut conversion);
        conversion
    }

    /// Lists first the completion whose last word was picked at least twice for its letters
    /// after the same word before it, and marks it to go before the readings of the whole
    /// buffer: the user chose it there over them twice. Only an entry whose letters do not
    /// spell its word to the end counts: one whose letters do is a pick of an ordinary
    /// reading, and it says nothing about completing. A completion that contradicts a typed
    /// tone (`agreeing` says which do not) is not moved: the memory does not help it there.
    fn put_settled_first(
        &self,
        latin: &str,
        left: &LeftContext,
        agreeing: &[bool],
        conversion: &mut Conversion,
    ) {
        let first_before = self.word_before_text(left);
        let completions = conversion.completions.iter().zip(agreeing);
        let settled = completions.into_iter().position(|(completion, agrees)| {
            if !agrees {
                return false;
            }
            let Some(last) = completion.words.last() else {
                return false;
            };
            let Some(letters) = latin.get(last.latin.clone()) else {
                return false;
            };
            let before = match completion.words.len() {
                0 | 1 => first_before.as_str(),
                more => completion.words[more - 2].text.as_str(),
            };
            self.memory.count(letters, before, &last.text) >= 2 && !self.spells(letters, &last.text)
        });
        if let Some(at) = settled {
            let completion = conversion.completions.remove(at);
            conversion.completions.insert(0, completion);
            conversion.completion_first = true;
        }
    }

    /// Whether `letters`, typed alone, spell the word `text` to its end, as one word.
    fn spells(&self, letters: &str, text: &str) -> bool {
        let Some(buffer) = Buffer::parse(letters).filter(|buffer| !buffer.is_empty()) else {
            return false;
        };
        let Some(word) = self.lexicon.find(text) else {
            return false;
        };
        let lattice = self.lattice(&buffer, false);
        (lattice.starting_at(0).iter())
            .any(|edge| edge.word == word.0 && usize::from(edge.stop) == buffer.len())
    }

    /// Whether some reading of the whole of `latin` begins with `word`, on the same letters.
    pub(crate) fn begins_a_reading(&self, latin: &str, word: &CandidateWord) -> bool {
        let Some(buffer) = Buffer::parse(latin).filter(|buffer| !buffer.is_empty()) else {
            return false;
        };
        let lattice = self.lattice(&buffer, true);
        let rests = self.rest_costs(&lattice, buffer.len());
        (lattice.starting_at(0).iter()).any(|edge| {
            self.candidate_word(&buffer, edge) == *word
                && (self.rest_after(&lattice, &rests, buffer.len(), edge)).is_some()
        })
    }

    /// What the rest of the buffer after `edge` costs at best, the sentence end included,
    /// with `edge`'s word as the word before it; `None` when nothing reads the rest.
    fn rest_after(
        &self,
        lattice: &Lattice,
        rests: &[Vec<(u32, f32, u32)>],
        letters: usize,
        edge: &Edge,
    ) -> Option<f32> {
        let next = usize::from(edge.next);
        if next == letters {
            return Some(self.costs.end(self.lexicon, edge.word));
        }
        rests[next]
            .iter()
            .map(|&(word, rest, at)| {
                let lift = lattice.lift_after(&lattice.edges[at as usize], edge.word);
                self.costs.given(self.lexicon, edge.word, word).0 + rest - lift
            })
            .min_by(f32::total_cmp)
    }

    /// What `edge` adds to a path whose last word is `prev`: its cost given that word, its
    /// fixed cost, less what the user's memory takes off after that word.
    pub(crate) fn added(&self, lattice: &Lattice, prev: u32, edge: &Edge) -> f32 {
        let (count, _) = self.costs.given(self.lexicon, prev, edge.word);
        count + edge.fixed - lattice.lift_after(edge, prev)
    }

    /// For each letter position: the words that can begin a reading of the buffer from there
    /// to its end, each with the cost of its cheapest such reading, not counting the word's
    /// cost given the word before it, and the edge that reading starts with. Only the
    /// [`BEAM_WORDS`] cheapest are kept at each position, as in the search the other way.
    fn rest_costs(&self, lattice: &Lattice, letters: usize) -> Vec<Vec<(u32, f32, u32)>> {
        let mut rests: Vec<Vec<(u32, f32, u32)>> = vec![Vec::new(); letters + 1];
        for letter in (1..letters).rev() {
            let mut here: Vec<(u32, f32, u32)> = lattice
                .numbered_at(letter)
                .filter_map(|(at, edge)| {
                    let rest = self.rest_after(lattice, &rests, letters, edge)?;
                    Some((edge.word, edge.fixed + rest, at))
                })
                .collect();
            here.sort_unstable_by(|a, b| {
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2))
            });
            here.dedup_by_key(|&mut (word, _, _)| word);
            if here.len() > BEAM_WORDS {
                here.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                here.truncate(BEAM_WORDS);
            }
            rests[letter] = here;
        }
        rests
    }

    /// The cheapest path over the whole buffer, taken apart; or, with `wanted`, the cheapest
    /// path whose text is exactly that. `None` when there is no such path.
    pub(crate) fn explain(
        &self,
        latin: &str,
        left: &LeftContext,
        wanted: Option<&str>,
    ) -> Option<Explanation> {
        let buffer = Buffer::parse(latin).filter(|buffer| !buffer.is_empty())?;
        let prev = self.word_before(left);
        let lattice = self.lattice(&buffer, wanted.is_none());
        let found = match wanted {
            None => self.search(
                &lattice,
                &lattice.arcs(None),
                buffer.len() + 1,
                (buffer.len(), None),
                prev,
            ),
            Some(text) => self.search_for(&buffer, &lattice, text, prev, false)?,
        };
        let &(total, end, last) = found.ends.first()?;

        let mut words = Vec::new();
        let mut before = prev;
        for at in found.path(last) {
            let edge = &lattice.edges[at as usize];
            let (count, pair_seen) = self.costs.given(self.lexicon, before, edge.word);
            let split = self.split(&buffer, edge).unwrap_or_default();
            words.push(WordCost {
                text: self.lexicon.text(WordId(edge.word)).to_string(),
                latin: buffer.bytes(edge.start as usize, edge.stop as usize),
                reading: self.lexicon.reading_syls(edge.reading).to_vec(),
                tones: self.lexicon.reading_tones(edge.reading).to_vec(),
                syllable_ends: (split.iter())
                    .map(|&(stop, next)| buffer.after_letter(usize::from(stop.min(next))))
                    .collect(),
                shares_consonant: split.iter().any(|&(stop, next)| next < stop),
                count,
                pair_seen,
                spelling: self.weights.spelling_weight * edge.spelling,
                penalty: self.weights.penalty_weight * edge.penalty,
                word: self.weights.word_cost,
                tone: match edge.misses {
                    0 => 0.0,
                    misses => tone_cost(self.weights) * f32::from(misses),
                },
                memory: edge.memory + lattice.lift_after(edge, before),
            });
            before = edge.word;
        }
        Some(Explanation {
            text: words.iter().map(|word| word.text.as_str()).collect(),
            words,
            end,
            total,
        })
    }

    /// Whether a word of `picked`, read from its letters in `latin`, contradicts a tone
    /// typed there: its cheapest reading over those letters, the tone cost counted, says a
    /// syllable with another tone than the digit after it. False when `latin` holds no
    /// digits.
    pub(crate) fn contradicts(&self, latin: &str, picked: &Candidate) -> bool {
        let Some(buffer) = Buffer::parse(latin).filter(Buffer::has_tones) else {
            return false;
        };
        let mut lattice = self.lattice(&buffer, false);
        self.complete(&buffer, &mut lattice);
        picked.words.iter().any(|word| {
            let Some(id) = self.lexicon.find(&word.text) else {
                return false;
            };
            let read = (lattice.edges.iter()).filter(|edge| {
                edge.word == id.0
                    && buffer.bytes(usize::from(edge.start), usize::from(edge.stop)) == word.latin
            });
            let least = read.map(|edge| edge.misses).min();
            least.is_some_and(|least| least > 0)
        })
    }

    /// Where each syllable of `edge`'s reading ends in the letters it was read from: for
    /// each, one past its last letter and where the next syllable starts (earlier, when the
    /// final consonant is shared). Of the ways the letters spell those syllables, the
    /// cheapest. `None` when there is none, as for a completion.
    fn split(&self, buffer: &Buffer, edge: &Edge) -> Option<Vec<(u8, u8)>> {
        let syls = self.lexicon.reading_syls(edge.reading);
        let letters = buffer.len();
        let mut spellings = vec![Vec::new(); letters];
        for (letter, spelled) in spellings.iter_mut().enumerate() {
            self.table.syllables(buffer, letter, spelled);
        }
        // For each syllable from the last, and each letter it could start at: the cheapest
        // way to spell it and the syllables after it, and where it ends.
        let mut best: Vec<Vec<Option<(f32, u8, u8)>>> = vec![vec![None; letters + 1]; syls.len()];
        for at in (0..syls.len()).rev() {
            for letter in usize::from(edge.start)..letters {
                for spelled in spellings[letter].iter().filter(|s| s.syl == syls[at]) {
                    let rest = if at + 1 == syls.len() {
                        ((spelled.stop, spelled.next) == (edge.stop, edge.next)).then_some(0.0)
                    } else {
                        (best[at + 1]
                            .get(usize::from(spelled.next))
                            .copied()
                            .flatten())
                        .map(|(cost, _, _)| cost)
                    };
                    let Some(rest) = rest else {
                        continue;
                    };
                    let cost = spelled.cost + rest;
                    if best[at][letter].is_none_or(|(known, _, _)| cost < known) {
                        best[at][letter] = Some((cost, spelled.stop, spelled.next));
                    }
                }
            }
        }
        let mut split = Vec::with_capacity(syls.len());
        let mut letter = usize::from(edge.start);
        for ways in &best {
            let (_, stop, next) = (*ways.get(letter)?)?;
            split.push((stop, next));
            letter = usize::from(next);
        }
        Some(split)
    }

    /// The id of the word the buffer follows: the sentence boundary at a known start, the
    /// last committed word if the lexicon has it, or else the longest lexicon word that text
    /// ends with (a host may pass a whole committed phrase).
    fn word_before(&self, left: &LeftContext) -> u32 {
        if left.at_start {
            return self.lexicon.boundary();
        }
        let Some(text) = left.last_word.as_deref() else {
            return NO_CONTEXT;
        };
        text.char_indices()
            .find_map(|(at, _)| self.lexicon.find(&text[at..]))
            .map_or(NO_CONTEXT, |word| word.0)
    }

    /// The lexicon word the buffer follows, as text: empty when there is none or the
    /// buffer starts a sentence.
    pub(crate) fn word_before_text(&self, left: &LeftContext) -> String {
        match self.word_before(left) {
            NO_CONTEXT => String::new(),
            word if word == self.lexicon.boundary() => String::new(),
            word => self.lexicon.text(WordId(word)).to_string(),
        }
    }

    fn candidate_word(&self, buffer: &Buffer, edge: &Edge) -> CandidateWord {
        CandidateWord {
            text: self.lexicon.text(WordId(edge.word)).to_string(),
            latin: buffer.bytes(edge.start as usize, edge.stop as usize),
        }
    }

    /// A reading of the whole buffer from the edges of its path.
    fn candidate(&self, buffer: &Buffer, lattice: &Lattice, path: &[u32], cost: f32) -> Candidate {
        let words: Vec<CandidateWord> = path
            .iter()
            .map(|&at| self.candidate_word(buffer, &lattice.edges[at as usize]))
            .collect();
        Candidate {
            text: words.iter().map(|word| word.text.as_str()).collect(),
            latin_len: buffer.consumed(buffer.len()),
            words,
            cost,
        }
    }

    /// Lists first the word the user settled on for exactly these letters, if the buffer can
    /// spell it: see `UserMemory::favourite`. A pick of a word the buffer spells, made after
    /// the very word the buffer follows, overrides it: the user chose that word in this
    /// context. A pick of a word the letters only begin (a completion) does not: it says
    /// nothing about the readings that spell every letter.
    ///
    /// When the buffer holds tone digits, the favourite must be spelled by words that all
    /// agree with them: a word that contradicts a typed tone is not the favourite there.
    fn put_favourite_first(&self, buffer: &Buffer, prev: u32, full: &mut Vec<Candidate>) {
        let picks = self.memory.picks(buffer.letters());
        if picks.is_empty() {
            return;
        }
        let toned = buffer.has_tones();
        let mut uncapped = None;
        let mut spelled = |text: &str| -> Option<Candidate> {
            let known = full.iter().find(|candidate| candidate.text == text);
            if let Some(known) = known.filter(|_| !toned) {
                return Some(known.clone());
            }
            let lattice = uncapped.get_or_insert_with(|| self.lattice(buffer, false));
            let found = self.search_for(buffer, lattice, text, prev, toned)?;
            let &(cost, _, last) = found.ends.first()?;
            Some(self.candidate(buffer, lattice, &found.path(last), cost))
        };
        if prev != NO_CONTEXT && prev != self.lexicon.boundary() {
            let before = self.lexicon.text(WordId(prev));
            // An entry of a completion has letters that do not spell its word; whether they
            // do is asked of the letters, not of this buffer, whose apostrophes may forbid a
            // word the letters spell.
            let letters = buffer.letters();
            if (picks.iter()).any(|pick| pick.before == before && self.spells(letters, &pick.text))
            {
                return;
            }
        }
        let mut readings: Vec<(String, Candidate)> = Vec::new();
        let favourite = self
            .memory
            .favourite(buffer.letters(), |text| match spelled(text) {
                Some(candidate) => {
                    readings.push((text.to_string(), candidate));
                    true
                }
                None => false,
            });
        let Some(text) = favourite else {
            return;
        };
        let Some((_, mut favourite)) = readings.into_iter().find(|(known, _)| known == text) else {
            return;
        };
        match full.iter().position(|candidate| candidate.text == text) {
            Some(0) => return,
            Some(at) => {
                full.remove(at);
            }
            None => {}
        }
        if let Some(best) = full.first() {
            favourite.cost = favourite.cost.min(best.cost - self.weights.memory_margin);
        }
        full.insert(0, favourite);
        full.truncate(FULL_LIMIT);
    }

    /// Searches only the paths whose words, joined, are exactly `wanted`. `None` when the
    /// buffer cannot spell it.
    ///
    /// The search runs over pairs of a letter position and a position in `wanted`: an edge
    /// may be taken from a pair only if its word is what `wanted` holds there. With
    /// `agreeing`, only if it also agrees with every tone typed over its letters.
    fn search_for(
        &self,
        buffer: &Buffer,
        lattice: &Lattice,
        wanted: &str,
        prev: u32,
        agreeing: bool,
    ) -> Option<Found> {
        let letters = buffer.len();
        let mut reached: Vec<Vec<usize>> = vec![Vec::new(); letters + 1];
        reached[0].push(0);
        let mut steps: Vec<(usize, usize, usize, usize, u32)> = Vec::new();
        for letter in 0..letters {
            reached[letter].sort_unstable();
            reached[letter].dedup();
            for at in reached[letter].clone() {
                let rest = &wanted[at..];
                for (edge_at, edge) in lattice.numbered_at(letter) {
                    if agreeing && edge.misses > 0 {
                        continue;
                    }
                    let text = self.lexicon.text(WordId(edge.word));
                    if rest.starts_with(text) {
                        let next = edge.next as usize;
                        reached[next].push(at + text.len());
                        steps.push((letter, at, next, at + text.len(), edge_at));
                    }
                }
            }
        }
        reached[letters].sort_unstable();
        reached[letters].dedup();

        let mut first = vec![0usize; letters + 2];
        for letter in 0..=letters {
            first[letter + 1] = first[letter] + reached[letter].len();
        }
        let node = |letter: usize, at: usize| {
            reached[letter]
                .binary_search(&at)
                .ok()
                .map(|position| first[letter] + position)
        };
        let goal = node(letters, wanted.len())?;
        let arcs: Vec<Arc> = steps
            .iter()
            .filter_map(|&(letter, at, next, next_at, edge)| {
                Some(Arc {
                    from: node(letter, at)? as u32,
                    to: node(next, next_at)? as u32,
                    edge,
                })
            })
            .collect();
        Some(self.search(lattice, &arcs, first[letters + 1], (goal, None), prev))
    }
}
