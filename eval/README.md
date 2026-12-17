# The evaluation set

`gold.tsv` says what a right answer is. It is UTF-8, one case per line, three fields separated by tabs, under the header line `latin`, `thai`, `tags`. No comments and no blank lines.

- **latin**: what is typed, in this user's spelling (`docs/spec.md`, "The user's spelling"). ASCII letters and apostrophes. Several buffers may be separated by single spaces.
- **thai**: what should come out, with as many space-separated pieces as the Latin side. Each buffer is converted with the piece before it as left context, and its first reading is compared with the matching piece.
- **tags**: two, separated by a comma. One gate class and one kind.
  - `user`: one of the user's own examples from the spec.
  - `must`: a competent reader agrees the expected text is clearly the most natural reading. Has to pass.
  - `stretch`: a slip, a toneless spelling that is ambiguous between common words, or another hard case. Tracked, not gated.
  - Kind: `word`, `phrase`, `particle` or `name`.

The same Latin may be on two lines with different expected text only if both lines are `stretch`.

## Who may add or change a case

Ben, or an agent that has not seen the decoder's output for that case. An expected text is never changed to match what the engine gives. A case that is wrong is fixed for a reason that does not mention the engine.

## What the set covers

Everyday words and phrases, names, particles, and the user's examples. Lines 1255 to 1271 are
chat and profane words (กู, มึง, แม่ง, สัส, ฟิน, ละกัน and the like), written from how people
type them; the ones a reader could take two ways are `stretch`. They were written by the same
person who added the missing words to `data/sources/extra.tsv`, so each expects a word the
lexicon now has: they check that those words can be typed, not how the engine copes with a
word it lacks. Three of them (`maeng` line 1256, `fin mak` line 1258, `up` line 1270) were
written after a review had quoted what the decoder gave for those inputs. The set has no case
yet that expects a word missing from the lexicon; such cases should come from someone who does
not edit the word list.

## Gates

From `docs/spec.md`, "Evaluation": every `user` case is the first candidate, apart from the ones the spec lists as not met yet; `must` cases are first at least 85% of the time and in the first three at least 95%.

`kunchai eval eval/gold.tsv` prints the numbers and every case that was not first. With `--gate` it exits 1 and prints a `CAUSE:` line when a gate is not met. `cargo test -p kunchai-cli` checks the file's format.
