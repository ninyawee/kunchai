//! The index from sound sequences to words: a tree in which each step is one syllable, built
//! when a lexicon is loaded. The decoder walks it with the syllables a stretch of typed Latin
//! could spell and collects the words it passes.

use super::WordId;
use crate::phon::Syl;
use crate::prelude::*;
use alloc::collections::VecDeque;

/// A place in the tree: the syllables walked so far from the root.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SoundNode(u32);

impl SoundNode {
    /// The node's number: see `SoundIndex::node`.
    pub fn number(self) -> usize {
        self.0 as usize
    }
}

/// A word said exactly as the syllables that lead to a node.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sounding {
    pub word: WordId,
    /// Which of the lexicon's readings this is, for `Lexicon::reading_syls`.
    pub reading: u32,
    /// The reading's penalty.
    pub penalty: f32,
}

/// See the module note.
pub struct SoundIndex {
    /// The syllable that leads to each node but the root; node `n` is led to by `steps[n - 1]`.
    /// A node's children sit side by side, in ascending order.
    steps: Vec<Syl>,
    /// For each node, where its children start in `steps`; one more entry closes the last.
    child_start: Vec<u32>,
    /// For each node, where its words start in `soundings`; one more entry closes the last.
    sounding_start: Vec<u32>,
    soundings: Vec<Sounding>,
}

impl SoundIndex {
    /// Builds the tree over every reading. `reading_start` gives each word's first reading,
    /// `syl_start` each reading's first syllable; both carry a closing entry.
    pub(super) fn build(
        reading_start: &[u32],
        syl_start: &[u32],
        syls: &[Syl],
        penalties: &[f32],
    ) -> SoundIndex {
        let readings = penalties.len();
        let said = |reading: u32| {
            let reading = reading as usize;
            &syls[syl_start[reading] as usize..syl_start[reading + 1] as usize]
        };
        let mut word_of = vec![0u32; readings];
        for word in 0..reading_start.len().saturating_sub(1) {
            for reading in reading_start[word]..reading_start[word + 1] {
                word_of[reading as usize] = word as u32;
            }
        }

        // The first four syllables as one number sort most readings without touching `syls`
        // again. Each takes 16 bits as its packed value plus one, so a missing syllable (zero)
        // sorts before every real one, as a shorter sequence must.
        let head: Vec<u64> = (0..readings as u32)
            .map(|reading| {
                let mut key = 0u64;
                for position in 0..4 {
                    let part = said(reading)
                        .get(position)
                        .map_or(0, |syl| u64::from(syl.bits()) + 1);
                    key = key << 16 | part;
                }
                key
            })
            .collect();
        let mut order: Vec<u32> = (0..readings as u32).collect();
        order.sort_unstable_by(|&a, &b| {
            head[a as usize]
                .cmp(&head[b as usize])
                .then_with(|| said(a).cmp(said(b)))
                .then(a.cmp(&b))
        });

        // Breadth first, so that a node's children are created one after another and the
        // child in slot `s` of `steps` is node `s + 1`.
        let mut index = SoundIndex {
            steps: Vec::new(),
            child_start: vec![0],
            sounding_start: vec![0],
            soundings: Vec::with_capacity(readings),
        };
        let mut pending = VecDeque::from([(0usize, readings, 0usize)]);
        while let Some((mut low, high, depth)) = pending.pop_front() {
            while low < high && said(order[low]).len() == depth {
                let reading = order[low];
                index.soundings.push(Sounding {
                    word: WordId(word_of[reading as usize]),
                    reading,
                    penalty: penalties[reading as usize],
                });
                low += 1;
            }
            index.sounding_start.push(index.soundings.len() as u32);
            while low < high {
                let step = said(order[low])[depth];
                let same = order[low..high].partition_point(|&r| said(r)[depth] == step);
                index.steps.push(step);
                pending.push_back((low, low + same, depth + 1));
                low += same;
            }
            index.child_start.push(index.steps.len() as u32);
        }
        index
    }

    /// Where every walk starts: no syllable yet.
    pub fn root(&self) -> SoundNode {
        SoundNode(0)
    }

    /// The syllables that can follow this node, in ascending order.
    pub fn children(&self, node: SoundNode) -> &[Syl] {
        let node = node.0 as usize;
        &self.steps[self.child_start[node] as usize..self.child_start[node + 1] as usize]
    }

    /// The node reached by the syllable at `position` in `children(node)`.
    pub fn child(&self, node: SoundNode, position: usize) -> SoundNode {
        SoundNode(self.child_start[node.0 as usize] + position as u32 + 1)
    }

    /// The node reached from `node` by `syl`, if any word goes that way.
    pub fn find(&self, node: SoundNode, syl: Syl) -> Option<SoundNode> {
        let position = self.children(node).binary_search(&syl).ok()?;
        Some(self.child(node, position))
    }

    /// The words said exactly as the syllables that lead to this node.
    pub fn soundings(&self, node: SoundNode) -> &[Sounding] {
        let node = node.0 as usize;
        &self.soundings[self.sounding_start[node] as usize..self.sounding_start[node + 1] as usize]
    }

    /// The node with this number. Nodes are numbered from the root, 0, breadth first, so a
    /// node's number is always larger than its parent's. `None` past the last node.
    pub fn node(&self, number: usize) -> Option<SoundNode> {
        (number < self.len()).then_some(SoundNode(number as u32))
    }

    /// Where the words said exactly as the syllables that lead to this node sit among all
    /// of them, for `sounding`.
    pub fn sounding_range(&self, node: SoundNode) -> core::ops::Range<u32> {
        let node = node.0 as usize;
        self.sounding_start[node]..self.sounding_start[node + 1]
    }

    /// The word said one way, by its place among all of them (`sounding_range`).
    pub fn sounding(&self, at: u32) -> Sounding {
        self.soundings[at as usize]
    }

    /// The number of nodes, the root included.
    pub fn len(&self) -> usize {
        self.steps.len() + 1
    }

    /// False: there is always a root.
    pub fn is_empty(&self) -> bool {
        false
    }
}
