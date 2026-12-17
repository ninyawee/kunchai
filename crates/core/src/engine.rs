//! The real engine: a lexicon, the decoder's weights and the user's memory, behind `Convert`.
//! See docs/spec.md, "Decoder".

use crate::convert::{Candidate, Conversion, Convert, LeftContext};
use crate::decode::{Costs, Decoder, Explanation, Weights};
use crate::latin::SpellingTable;
use crate::lexicon::{Lexicon, LexiconError};
use crate::memory::UserMemory;
use core::cell::RefCell;

/// Turns typed Latin into ranked Thai with a lexicon, and learns from what the user picks.
pub struct Engine {
    lexicon: Lexicon,
    table: SpellingTable,
    weights: Weights,
    costs: Costs,
    memory: UserMemory,
    /// The buffer last converted and its context, so that `learn`, which is not given the
    /// context, can remember the first word of a pick after the word it followed.
    last: RefCell<Option<(String, LeftContext)>>,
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
            last: RefCell::new(None),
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

    /// The buffer `latin` belongs to and the context it was last converted with: the
    /// buffer last converted, when `latin` is it or the start of it (a caller may pass only
    /// the part a row uses); otherwise `latin` itself with no context.
    fn context_of(&self, latin: &str) -> (String, LeftContext) {
        let last = self.last.borrow();
        match &*last {
            Some((buffer, left)) if buffer.starts_with(latin) => (buffer.clone(), left.clone()),
            _ => (latin.to_string(), LeftContext::default()),
        }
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

impl Convert for Engine {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        *self.last.borrow_mut() = Some((latin.to_string(), left.clone()));
        self.decoder().convert(latin, left)
    }

    /// Remembers the words of `picked` that `over` does not have on the same letters, each
    /// under its letters and after the word before it: in `picked`, or for the first word the
    /// word the buffer followed when it was last converted (any word, when none is known).
    /// Forgets, in that same context, the words of `over` that `picked` replaced on the
    /// letters it covers; words of `over` after what `picked` covers are left alone.
    ///
    /// The remembered words are made cheaper, between them, until `picked` leads the
    /// buffer's conversion, its first word leading for a row that covers part of the buffer.
    /// A first pick of words never picked before, over a first choice that still leads,
    /// moves them only `Weights::memory_once` of the way. No entry is lifted past
    /// `UserMemory::MAX_LIFT`.
    ///
    /// Without `over`, the engine compares `picked` with its own first reading of `latin`:
    /// a row that already leads teaches nothing, and with no reading at all every word of
    /// `picked` is remembered. A word the lexicon does not have, or whose range does not
    /// lie in `latin`, is not remembered.
    fn learn(&mut self, latin: &str, picked: &Candidate, over: Option<&Candidate>) {
        let (buffer, left) = self.context_of(latin);
        let latin = buffer.as_str();
        if self.behind(latin, &left, picked) == Standing::Leads {
            return;
        }
        let own;
        let over = match over {
            Some(over) => Some(over),
            None => {
                own = self.convert(latin, &left).full.into_iter().next();
                own.as_ref()
            }
        };
        let first_before = self.decoder().word_before_text(&left);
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
        if let Some(over) = over {
            for (word, key) in over.words.iter().zip(&over_keys) {
                let Some((letters, before, text)) = key else {
                    continue;
                };
                if word.latin.start < covered && !picked_keys.contains(key) {
                    self.memory.forget(letters, before, text);
                }
            }
        }
        let new: Vec<Key> = (picked_keys.iter().flatten())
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
        for (letters, before, text) in &new {
            self.memory.record(letters, before, text, 0.0, 0.0);
        }
        let margin = self.weights.memory_margin.max(0.0);
        let once = self.weights.memory_once.clamp(0.0, 1.0);
        for round in 0..LEARN_ROUNDS {
            let (behind, rival) = match self.behind_with_rival(latin, &left, picked) {
                (Standing::Leads, _) => break,
                (Standing::Behind(behind), rival) => (behind, rival),
                // Nothing to compare with: the margin, once.
                (Standing::Unknown, rival) if round == 0 => (0.0, rival),
                (Standing::Unknown, _) => break,
            };
            // Lift only the words that tell `picked` apart from the reading in its way.
            let rival_keys = rival.as_ref().map(keys).unwrap_or_default();
            let apart: Vec<&Key> = (new.iter())
                .filter(|key| !rival_keys.contains(&Some((*key).clone())))
                .collect();
            if apart.is_empty() {
                break;
            }
            let mut step = (behind + margin) / apart.len() as f32;
            // A first pick moves part of the way while the engine's own choice still leads.
            let over_leads =
                (rival.as_ref().zip(over)).is_some_and(|(rival, over)| rival.text == over.text);
            if fresh && over_leads {
                if round > 0 {
                    break;
                }
                step *= once;
            }
            let mut grew = false;
            for (letters, before, text) in apart {
                grew |= self.memory.raise(letters, before, text, step);
            }
            if !grew {
                break;
            }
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
