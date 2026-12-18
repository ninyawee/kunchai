//! The path search: the cheapest ways to cross a graph of words from its first node to a
//! goal, where a word's cost depends on the word before it.
//!
//! Nodes are numbered so that every arc goes to a higher number, and are settled in that
//! order. What is kept at a node is a short list of the cheapest paths for each different
//! last word, since the last word is all the next word's cost depends on.

use super::lattice::Lattice;
use super::{BEAM_WORDS, Decoder, PATHS_PER_WORD};
use crate::prelude::*;

/// One step in the graph: the lattice edge `edge` taken from node `from` to node `to`.
/// A search is given its arcs in ascending order of `from`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arc {
    pub from: u32,
    pub to: u32,
    pub edge: u32,
}

/// A path so far: its last word, the edge that added it, and the path it extends.
#[derive(Clone, Copy)]
struct Step {
    cost: f32,
    word: u32,
    edge: u32,
    back: u32,
}

/// Marks the start of every path in `Step::edge` and `Step::back`.
const START: u32 = u32::MAX;

/// What a search found.
pub(crate) struct Found {
    steps: Vec<Step>,
    /// The paths that reach the goal, cheapest first: the whole cost, the sentence-end part
    /// of it, and the path's last step for `path`.
    pub ends: Vec<(f32, f32, u32)>,
    /// The same for the paths that reach the second goal, where completions end.
    pub completed: Vec<(f32, f32, u32)>,
}

impl Found {
    /// The lattice edges of the path that ends in `last`, in order.
    pub(crate) fn path(&self, last: u32) -> Vec<u32> {
        let mut edges = Vec::new();
        let mut at = last;
        while at != START {
            let step = self.steps[at as usize];
            if step.edge != START {
                edges.push(step.edge);
            }
            at = step.back;
        }
        edges.reverse();
        edges
    }
}

impl Decoder<'_> {
    /// Finds the cheapest paths from node 0 to `goal`, and to `completed` when it is given,
    /// in a graph of `nodes` nodes whose arcs carry edges of `lattice`. `prev` is the id of
    /// the word before the first word. Nothing goes on from either goal, and the paths to
    /// `goal` are the same whether `completed` is given or not, as long as no arc to
    /// `completed` reaches another node.
    pub(crate) fn search(
        &self,
        lattice: &Lattice,
        arcs: &[Arc],
        nodes: usize,
        (goal, completed): (usize, Option<usize>),
        prev: u32,
    ) -> Found {
        let mut found = Found {
            steps: Vec::new(),
            ends: Vec::new(),
            completed: Vec::new(),
        };
        let mut arriving: Vec<Vec<Step>> = vec![Vec::new(); nodes];
        arriving[0].push(Step {
            cost: 0.0,
            word: prev,
            edge: START,
            back: START,
        });
        let mut next_arc = 0;
        for node in 0..nodes {
            let first_arc = next_arc;
            while next_arc < arcs.len() && arcs[next_arc].from as usize == node {
                next_arc += 1;
            }
            let mut arrived = core::mem::take(&mut arriving[node]);
            if arrived.is_empty() {
                continue;
            }

            // The cheapest few paths for each last word.
            arrived.sort_unstable_by(|a, b| {
                (a.word.cmp(&b.word))
                    .then(a.cost.total_cmp(&b.cost))
                    .then(a.edge.cmp(&b.edge))
                    .then(a.back.cmp(&b.back))
            });
            let mut kept: Vec<Step> = Vec::with_capacity(arrived.len());
            for same_word in arrived.chunk_by(|a, b| a.word == b.word) {
                kept.extend_from_slice(&same_word[..same_word.len().min(PATHS_PER_WORD)]);
            }

            if node == goal || Some(node) == completed {
                let ends = if node == goal {
                    &mut found.ends
                } else {
                    &mut found.completed
                };
                for step in kept {
                    let end = self.costs.end(self.lexicon, step.word);
                    ends.push((step.cost + end, end, found.steps.len() as u32));
                    found.steps.push(step);
                }
                continue;
            }

            // Only the last words with the cheapest paths go on.
            let mut words: Vec<(f32, u32)> = kept
                .chunk_by(|a, b| a.word == b.word)
                .map(|same_word| (same_word[0].cost, same_word[0].word))
                .collect();
            if words.len() > BEAM_WORDS {
                words.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let mut going_on: Vec<u32> = words[..BEAM_WORDS].iter().map(|w| w.1).collect();
                going_on.sort_unstable();
                kept.retain(|step| going_on.binary_search(&step.word).is_ok());
            }

            let base = found.steps.len();
            found.steps.extend_from_slice(&kept);
            for arc in &arcs[first_arc..next_arc] {
                let edge = &lattice.edges[arc.edge as usize];
                let mut best = [(f32::INFINITY, START); PATHS_PER_WORD];
                for (offset, same_word) in group_offsets(&kept) {
                    let added = self.added(lattice, same_word[0].word, edge);
                    for (position, step) in same_word.iter().enumerate() {
                        let cost = step.cost + added;
                        let Some(slot) = best.iter().position(|&(other, _)| cost < other) else {
                            // Paths of one word are in ascending order of cost.
                            break;
                        };
                        best[slot..].rotate_right(1);
                        best[slot] = (cost, (base + offset + position) as u32);
                    }
                }
                for (cost, back) in best {
                    if back != START {
                        arriving[arc.to as usize].push(Step {
                            cost,
                            word: edge.word,
                            edge: arc.edge,
                            back,
                        });
                    }
                }
            }
        }
        for ends in [&mut found.ends, &mut found.completed] {
            ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        }
        found
    }
}

/// The runs of steps that share a last word, each with the position of its first step.
fn group_offsets(steps: &[Step]) -> impl Iterator<Item = (usize, &[Step])> {
    let mut offset = 0;
    steps.chunk_by(|a, b| a.word == b.word).map(move |group| {
        let at = offset;
        offset += group.len();
        (at, group)
    })
}
