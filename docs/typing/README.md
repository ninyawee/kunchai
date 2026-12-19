# How much work does a Thai sentence take?

[Watch both layouts from the typist’s seat](../media/typing.mp4) · [Inspect each replay](travel.csv) · [See the 15 messages](sentences.tsv)

## Time yourself

Download [timer.html](timer.html) and open it locally with both keyboards installed. Switch to the indicated input method before starting each round. The page compares the same three sentences in pairs, alternates which keyboard goes first and reverses the starting order on a repeat. Enter the entire message including corrections. The timer starts on the first typing event the browser sees and ends when the exact committed text matches. A system IME can consume keys before the browser sees them. CPM uses Thai Unicode code points, including combining marks. The page sends nothing out.

## Reproduce the replay

On Linux with the repository Rust toolchain, a C compiler, libxkbcommon development files, XKB layout data and Python 3.10 or later, run from the repository root.

```sh
cargo run --release --locked -p kunchai-lexgen -- build
docs/typing/run.sh
```

The run writes [travel.csv](travel.csv). The published run used commit `003bb69` and lexicon SHA-256 `2115d79473f0f69f1b9bda8025354829b7671dd9c170ab65bdffca57cf896b97`.

- The 15 messages are authored everyday examples, including the README invitation. They are a small convenience sample. We also replayed every phrase in [the project evaluation set](../../eval/README.md). These examples overlap with known vocabulary and are not an independent sample of Thai writing.
- Spaces in the inputs separate conversion groups. Concatenate the Thai groups without spaces. Start each case with empty learning history. Type each Latin group through the Rust engine’s C API, press Tab until the intended first-page candidate is selected, then Space. Check the complete committed string. This assumes the typist knows which candidate to choose. We did not optimize spelling, try later pages, repair errors or time candidate reading.
- A blank Kunchai result identifies an unavailable conversion under those rules. The sentence containing `file` for ไฟล์ failed, as did four phrases. Both layouts use only the exact matches in paired totals. The clean invitation takes 57 presses. The older illustrated demo adds a typo and Backspace.
- For Kedmanee, use XKB Thai basic. Count a press for each character and one opposite-hand Shift per consecutive shifted run. In the CSV, L and R denote the Shift keys, ~ denotes Tab and a literal space denotes Space. The video uses illustrative timing and hand positions.
- For distance, start the fingers on ASDF and JKL plus semicolon. Assign each column to its usual touch-typing finger, with two central columns per index finger. Use a staggered ANSI layout with 19.05 mm pitch. The left pinky takes Tab and the right thumb rests on Space. Sum each finger’s straight-line movements between consecutive assigned key centers, returning home at the end of each message. A repeated key or stationary thumb adds no horizontal travel. The model omits vertical motion, simultaneous movement, hand repositioning, fatigue and candidate lookup.
- With an alternative rule that returns every finger home after every key, the 14 matched sentences total 15.29 m for Kedmanee and 12.59 m for Kunchai, an 18% reduction. The difference between models is a reason to measure your own speed.

Across the 361 matching phrases, Kunchai used fewer presses on 46, tied on 65 and used more on 250. Its modeled travel was shorter on 305. The full totals were 3,486 presses and 64.66 m for Kunchai versus 3,059 and 91.85 m for Kedmanee.
