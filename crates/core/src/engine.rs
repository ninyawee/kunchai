//! The real engine: a lexicon, the decoder's weights and the user's memory, behind `Convert`.
//! See docs/spec.md, "Decoder".

use crate::convert::{Candidate, Conversion, Convert, LeftContext};
use crate::decode::{Costs, Decoder, Explanation, Weights};
use crate::latin::SpellingTable;
use crate::lexicon::{Lexicon, LexiconError};
use crate::memory::UserMemory;
use crate::prelude::*;

/// Turns typed Latin into ranked Thai with a lexicon, and learns from what the user picks.
pub struct Engine {
    lexicon: Lexicon,
    table: SpellingTable,
    weights: Weights,
    costs: Costs,
    memory: UserMemory,
}

/// Where a row stands in a conversion: see `Engine::behind`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Standing {
    Leads,
    Behind(f32),
    Unknown,
}

/// A word as the memory keeps it: its letters, the word before it, and its text.
type Key = (String, String, String);

/// The most times `learn` makes the words of one pick cheaper while it still trails.
const LEARN_ROUNDS: usize = 4;

/// How many halvings `keep_first_row` tries when it scales a first pick's lifts down.
const KEEP_STEPS: usize = 8;

impl Engine {
    /// Builds an engine over lexicon bytes (the contents of `lexicon.bin`), with the default
    /// weights and an empty memory.
    pub fn new(lexicon_bytes: &[u8]) -> Result<Engine, LexiconError> {
        Engine::with_weights(lexicon_bytes, Weights::default())
    }

    /// Builds an engine over lexicon bytes with the given weights.
    pub fn with_weights(lexicon_bytes: &[u8], weights: Weights) -> Result<Engine, LexiconError> {
        Ok(Engine::from_lexicon(
            Lexicon::from_bytes(lexicon_bytes)?,
            weights,
        ))
    }

    /// Builds an engine over a lexicon that is already read.
    pub fn from_lexicon(lexicon: Lexicon, weights: Weights) -> Engine {
        Engine {
            costs: Costs::new(&lexicon, &weights),
            lexicon,
            table: SpellingTable::new(),
            weights,
            memory: UserMemory::new(),
        }
    }

    /// The weights in use.
    pub fn weights(&self) -> &Weights {
        &self.weights
    }

    /// Replaces the weights. The lexicon and the memory stay as they are.
    pub fn set_weights(&mut self, weights: Weights) {
        self.costs = Costs::new(&self.lexicon, &weights);
        self.weights = weights;
    }

    /// The lexicon the engine ranks with.
    pub fn lexicon(&self) -> &Lexicon {
        &self.lexicon
    }

    /// What the engine remembers of the user's picks.
    pub fn memory(&self) -> &UserMemory {
        &self.memory
    }

    /// The best reading of the whole buffer with its cost taken apart word by word: the
    /// first candidate `convert` would give before the user's settled favourite is moved up.
    /// `None` when nothing covers the buffer.
    pub fn explain(&self, latin: &str, left: &LeftContext) -> Option<Explanation> {
        self.decoder().explain(latin, left, None)
    }

    /// The cheapest way the buffer spells exactly `thai`, with its cost taken apart, whether
    /// or not `convert` would list it. `None` when the buffer cannot spell it. Compared with
    /// `explain`, this shows what an expected answer lost by.
    pub fn explain_text(&self, latin: &str, left: &LeftContext, thai: &str) -> Option<Explanation> {
        self.decoder().explain(latin, left, Some(thai))
    }

    /// Where `picked` stands in the conversion of `latin` by cost: whether the best reading
    /// that agrees with it is cheaper than every other, or how much more it costs than the
    /// cheapest other. A row that covers the whole buffer agrees by its text; a row that
    /// covers part of it, by its first word on the same letters. The favourite moved first
    /// does not count as leading by being moved: its words must also lead where it is not.
    fn behind_with_rival(
        &self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
    ) -> (Standing, Option<Candidate>) {
        let conversion = self.convert(latin, left);
        if let Some(completion) = completion_in(&conversion, picked) {
            // A completion is compared with the other completions: it cannot lead the
            // readings of the whole buffer by its cost, only by being picked twice.
            let rival = (conversion.completions.iter()).find(|row| row.text != picked.text);
            let standing = match rival {
                Some(rival) if completion.cost >= rival.cost => {
                    Standing::Behind(completion.cost - rival.cost)
                }
                _ => Standing::Leads,
            };
            return (standing, rival.cloned());
        }
        let whole =
            picked.words.len() > 1 || picked.latin_len >= latin.trim_end_matches('\'').len();
        let first_word = picked.words.first();
        if !whole && first_word.is_none() {
            return (Standing::Unknown, None);
        }
        let agrees = |row: &Candidate| match whole {
            true => row.text == picked.text,
            false => row.words.first() == first_word,
        };
        let cost = if whole {
            (self.explain_text(latin, left, &picked.text)).map(|found| found.total)
        } else {
            let rows = conversion.full.iter().chain(&conversion.prefix);
            rows.filter(|row| agrees(row))
                .map(|row| row.cost)
                .reduce(f32::min)
        };
        let rivals = if conversion.full.is_empty() {
            &conversion.prefix
        } else {
            &conversion.full
        };
        let rival = rivals.iter().find(|row| !agrees(row));
        let standing = match (cost, rival) {
            (Some(cost), Some(rival)) if cost < rival.cost => Standing::Leads,
            (Some(cost), Some(rival)) => Standing::Behind(cost - rival.cost),
            (Some(_), None) => Standing::Leads,
            (None, _) => Standing::Unknown,
        };
        (standing, rival.cloned())
    }

    /// Where `picked` stands in the conversion of `latin`: see `behind_with_rival`.
    fn behind(&self, latin: &str, left: &LeftContext, picked: &Candidate) -> Standing {
        self.behind_with_rival(latin, left, picked).0
    }

    /// How much `text` must be made cheaper to lead, by `margin`, the one-word readings of
    /// `letters` typed alone after `left`: 0 when it does already, or when it is not one of
    /// them.
    fn own_need(&self, letters: &str, left: &LeftContext, text: &str, margin: f32) -> f32 {
        let Some(cost) = self
            .explain_text(letters, left, text)
            .map(|found| found.total)
        else {
            return 0.0;
        };
        let conversion = self.convert(letters, left);
        let others = (conversion.full.iter())
            .filter(|row| row.words.len() == 1 && row.text != text)
            .map(|row| row.cost)
            .reduce(f32::min);
        others.map_or(0.0, |other| (cost - other + margin).max(0.0))
    }

    /// After a first pick of words never picked before: if the lifts it gave put first a
    /// reading that is neither `over` nor `picked`, scales them down until `over` or `picked`
    /// is first again. A first pick never offers the user a text they did not see first or
    /// choose.
    fn keep_first_row(
        &mut self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
        over: &Candidate,
        new: &[Key],
    ) {
        let fine = |engine: &Engine| {
            let conversion = engine.convert(latin, left);
            (conversion.first())
                .is_none_or(|first| first.text == over.text || first.text == picked.text)
        };
        if fine(self) {
            return;
        }
        let lifts: Vec<f32> = (new.iter())
            .map(|(letters, before, text)| self.memory.lift(letters, before, text))
            .collect();
        let scale = |engine: &mut Engine, by: f32| {
            for ((letters, before, text), lift) in new.iter().zip(&lifts) {
                engine.memory.set_lift(letters, before, text, lift * by);
            }
        };
        let (mut good, mut bad) = (0.0f32, 1.0f32);
        for _ in 0..KEEP_STEPS {
            let mid = (good + bad) / 2.0;
            scale(self, mid);
            if fine(self) {
                good = mid;
            } else {
                bad = mid;
            }
        }
        // Half of what was still safe, so that the first row does not hang on a tie.
        scale(self, good / 2.0);
    }

    fn decoder(&self) -> Decoder<'_> {
        Decoder {
            lexicon: &self.lexicon,
            table: &self.table,
            weights: &self.weights,
            costs: &self.costs,
            memory: &self.memory,
        }
    }
}

/// The letters the first word of `picked` is typed with alone: its letters in `latin`, except
/// that a final it shares across a tone digit with what follows (`wa0n` in `wa0nee3`) goes
/// before that digit (`wan0`), where the digit ends the word when it is typed alone.
fn typed_alone(latin: &str, picked: &Candidate) -> String {
    let Some(word) = picked.words.first() else {
        return String::new();
    };
    let typed = latin.get(word.latin.clone()).unwrap_or_default();
    let shared_from = (picked.words.get(1)).map_or(picked.latin_len, |next| next.latin.start);
    let digit = shared_from.checked_sub(1).filter(|&digit| {
        word.latin.start < digit
            && shared_from < word.latin.end
            && latin.as_bytes().get(digit).is_some_and(u8::is_ascii_digit)
    });
    let moved = digit.and_then(|digit| {
        Some(
            [
                latin.get(word.latin.start..digit)?,
                latin.get(shared_from..word.latin.end)?,
                latin.get(digit..shared_from)?,
            ]
            .concat(),
        )
    });
    moved.unwrap_or_else(|| typed.to_string())
}

/// The completion of `conversion` that `picked` is, if it is one: a row with its text among
/// the completions and not among the readings that spell every letter.
fn completion_in<'c>(conversion: &'c Conversion, picked: &Candidate) -> Option<&'c Candidate> {
    if conversion.full.iter().any(|row| row.text == picked.text) {
        return None;
    }
    (conversion.completions.iter()).find(|row| row.text == picked.text)
}

impl Convert for Engine {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        self.decoder().convert(latin, left)
    }

    /// Remembers the words of `picked` that `over` does not have on the same letters, each
    /// under its letters and after the word before it: in `picked`, or for the first word the
    /// word in `left` (any word, when none is known).
    /// Forgets, in that same context, the words of `over` that `picked` replaced on the
    /// letters it covers; words of `over` after what `picked` covers are left alone.
    ///
    /// The remembered words are made cheaper, between them, until `picked` leads the
    /// buffer's conversion, its first word leading for a row that covers part of the buffer.
    /// A word picked from the start of the buffer is lifted at most until it leads the
    /// one-word readings of its own letters by `Weights::memory_margin`, and may then not
    /// lead the buffer it was picked from. After a word that bound holds for its first pick
    /// there only: picked there again, it is lifted until it leads, as its entry holds only
    /// after that word. If no reading of the whole buffer begins with it,
    /// it is remembered with no lift. The first word of a several-word row picked with no
    /// word before has the same bound, because its entry holds after any word: the row puts
    /// the rest of what it needs on its later words, which hold only after the word before
    /// them, and past the bound only what they cannot hold.
    ///
    /// A first pick of words never picked before, over a first choice that still leads,
    /// moves them only `Weights::memory_once` of the way, and less if that would put first
    /// a reading that is neither `over` nor `picked`. No entry is lifted past
    /// `UserMemory::MAX_LIFT`.
    ///
    /// A completion is compared with the other completions of the buffer: it is lifted the
    /// whole way at once until it leads them, and it is counted even when it does already,
    /// since a completion picked twice is shown before the readings that spell every letter
    /// (`Conversion::completion_first`). Picked over a reading that spells every letter, it
    /// replaces nothing: that reading's words are not forgotten. A row picked over a
    /// completion shown first that way is always learned.
    ///
    /// Without `over`, the engine compares `picked` with its own first row for `latin`:
    /// a row that already leads teaches nothing, and with no reading at all every word of
    /// `picked` is remembered. A word the lexicon does not have, or whose range does not
    /// lie in `latin`, is not remembered.
    ///
    /// Tone digits in `latin` are not part of what is remembered: an entry is kept under
    /// the letters alone. A row with a word that contradicts a typed tone teaches nothing:
    /// the memory could not make it lead there, and either the digit or the row was a slip.
    fn learn(
        &mut self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
        over: Option<&Candidate>,
    ) {
        if self.decoder().contradicts(latin, picked) {
            return;
        }
        let whole =
            picked.words.len() > 1 || picked.latin_len >= latin.trim_end_matches('\'').len();
        // A word picked from the start of the buffer that no reading of the whole buffer
        // begins with can never lead it: it is remembered, and lifted by nothing. Its own
        // cost is not comparable with the cost of a whole reading.
        let readable = whole
            || (picked.words.first())
                .is_some_and(|word| self.decoder().begins_a_reading(latin, word));
        // A completion that leads the other completions is still counted: picked twice, it
        // goes before the readings that spell every letter. And a reading picked over a
        // completion that was put first that way is learned whatever its cost, so that the
        // completion's entries are forgotten.
        let conversion = self.convert(latin, left);
        let completion = completion_in(&conversion, picked).is_some();
        let settled = conversion.completion_first;
        if readable
            && !completion
            && !settled
            && self.behind(latin, left, picked) == Standing::Leads
        {
            return;
        }
        let own;
        let over = match over {
            Some(over) => Some(over),
            None => {
                own = self.convert(latin, left).first().cloned();
                own.as_ref()
            }
        };
        let first_before = self.decoder().word_before_text(left);
        // A word as the memory keeps it: its letters, the word before it, its text.
        let keys = |candidate: &Candidate| -> Vec<Option<Key>> {
            let words = &candidate.words;
            (words.iter().enumerate())
                .map(|(at, word)| {
                    let letters = latin.get(word.latin.clone())?;
                    let before = match at.checked_sub(1) {
                        Some(at) => words[at].text.clone(),
                        None => first_before.clone(),
                    };
                    Some((letters.to_string(), before, word.text.clone()))
                })
                .collect()
        };
        let picked_keys = keys(picked);
        let over_keys = over.map(keys).unwrap_or_default();
        let covered = picked.words.iter().map(|word| word.latin.end).max();
        let covered = covered.unwrap_or(picked.latin_len);
        // A completion picked over a reading that spells every letter does not replace it:
        // that reading's words are not forgotten.
        let replaces =
            !completion || over.is_none_or(|over| completion_in(&conversion, over).is_some());
        if let Some(over) = over.filter(|_| replaces) {
            for (word, key) in over.words.iter().zip(&over_keys) {
                let Some((letters, before, text)) = key else {
                    continue;
                };
                if word.latin.start < covered && !picked_keys.contains(key) {
                    self.memory.forget(letters, before, text);
                }
            }
        }
        // A completion teaches only the word it completes. The words before it spell their
        // letters in full, so an entry for one of them would change the readings of those
        // letters wherever they are typed, by what a completion trails the other completions
        // and not by what a reading would need.
        let completed = picked_keys.last().cloned().flatten();
        let new: Vec<Key> = (picked_keys.iter().flatten())
            .filter(|key| !completion || Some(*key) == completed.as_ref())
            .filter(|key| !over_keys.contains(&Some((*key).clone())))
            .filter(|(letters, _, text)| {
                self.lexicon.find(text).is_some() && UserMemory::spelling(letters).is_some()
            })
            .cloned()
            .collect();
        if new.is_empty() {
            return;
        }
        let fresh = (new.iter())
            .all(|(letters, before, text)| self.memory.count(letters, before, text) == 0);
        // The first word of a row that covers part of the buffer is lifted at most until it
        // leads the one-word readings of its own letters: that is all the pick says about
        // those letters elsewhere. So is the first word of a several-word row when no word
        // came before, as its entry then holds after any word; what it cannot take goes to
        // the later words, which hold only after the word before them in the pick.
        // After a word, a start word picked there before is not limited: its entry holds only
        // after that word, and a phrase corrected one word at a time must come first.
        let first_key = picked_keys.first().cloned().flatten();
        let again = (first_key.as_ref())
            .is_some_and(|(letters, before, text)| self.memory.count(letters, before, text) > 0);
        let limited = if first_before.is_empty() {
            !whole || picked.words.len() > 1
        } else {
            !whole && !again
        };
        let margin = self.weights.memory_margin.max(0.0);
        let mut limits: Vec<Option<f32>> = Vec::with_capacity(new.len());
        for key in &new {
            let limit = (limited && Some(key) == first_key.as_ref()).then(|| {
                let (letters, before, text) = key;
                let alone = typed_alone(latin, picked);
                self.memory.lift(letters, before, text) + self.own_need(&alone, left, text, margin)
            });
            limits.push(limit);
        }
        for (letters, before, text) in &new {
            self.memory.record(letters, before, text, 0.0, 0.0);
        }
        if !readable {
            return;
        }
        let once = self.weights.memory_once.clamp(0.0, 1.0);
        for round in 0..LEARN_ROUNDS {
            let (behind, rival) = match self.behind_with_rival(latin, left, picked) {
                (Standing::Leads, _) => break,
                (Standing::Behind(behind), rival) => (behind, rival),
                // Nothing to compare with: the margin, once.
                (Standing::Unknown, rival) if round == 0 => (0.0, rival),
                (Standing::Unknown, _) => break,
            };
            // Lift only the words that tell `picked` apart from the reading in its way.
            let rival_keys = rival.as_ref().map(keys).unwrap_or_default();
            let apart: Vec<(&Key, Option<f32>)> = (new.iter().zip(&limits))
                .filter(|(key, _)| !rival_keys.contains(&Some((*key).clone())))
                .map(|(key, limit)| (key, *limit))
                .collect();
            if apart.is_empty() {
                break;
            }
            let mut step = (behind + margin) / apart.len() as f32;
            // A first pick moves part of the way while the engine's own choice still leads.
            let over_leads =
                (rival.as_ref().zip(over)).is_some_and(|(rival, over)| rival.text == over.text);
            // A completion is lifted the whole way at once: it leads only the other
            // completions, never a reading that spells every letter.
            if fresh && over_leads && !completion {
                if round > 0 {
                    break;
                }
                step *= once;
            }
            // A limited word takes what room its limit leaves, the other words share the
            // rest, and only what they cannot hold goes past the limit: never for a row that
            // covers part of the buffer.
            let most = UserMemory::MAX_LIFT as f32 / 100.0;
            let lifts: Vec<f32> = (apart.iter())
                .map(|((letters, before, text), _)| self.memory.lift(letters, before, text))
                .collect();
            let mut give = vec![0.0f32; apart.len()];
            let mut spare = step * apart.len() as f32;
            for (at, (_, limit)) in apart.iter().enumerate() {
                if let Some(limit) = limit {
                    give[at] = step.min(limit - lifts[at]).min(most - lifts[at]).max(0.0);
                    spare -= give[at];
                }
            }
            let open = apart.iter().filter(|(_, limit)| limit.is_none()).count();
            if open > 0 {
                let share = spare / open as f32;
                for (at, (_, limit)) in apart.iter().enumerate() {
                    if limit.is_none() {
                        give[at] = share.min(most - lifts[at]).max(0.0);
                        spare -= give[at];
                    }
                }
            }
            if whole {
                for (at, (_, limit)) in apart.iter().enumerate() {
                    if limit.is_some() && spare > 0.0 {
                        let more = spare.min(most - lifts[at] - give[at]).max(0.0);
                        give[at] += more;
                        spare -= more;
                    }
                }
            }
            let mut grew = false;
            for (((letters, before, text), _), nats) in apart.into_iter().zip(give) {
                grew |= self.memory.raise(letters, before, text, nats);
            }
            if !grew {
                break;
            }
        }
        if fresh && let Some(over) = over {
            self.keep_first_row(latin, left, picked, over, &new);
        }
    }

    fn export_memory(&self) -> String {
        self.memory.export()
    }

    /// Restores what `export_memory` wrote, keeping only entries whose words the lexicon
    /// has: a lexicon built again may have dropped some.
    fn import_memory(&mut self, text: &str) {
        self.memory.import(text);
        let lexicon = &self.lexicon;
        self.memory.retain(|before, text| {
            lexicon.find(text).is_some() && (before.is_empty() || lexicon.find(before).is_some())
        });
    }
}
