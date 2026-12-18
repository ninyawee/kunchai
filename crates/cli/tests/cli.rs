//! The commands end to end: in process through `kunchai_cli::run`, and as the built binary
//! where the process itself matters (exit codes, a machine with no lexicon).

use kunchai_cli::{EXIT_FAILED, EXIT_GATE_NOT_MET, EXIT_OK, Streams, run, run_gates};
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a command did.
struct Ran {
    code: u8,
    out: String,
    err: String,
}

/// Runs a command line in process with `input` on standard input and an empty environment.
fn kunchai(args: &[&str], input: &str) -> Ran {
    kunchai_prompting(args, input, false)
}

fn kunchai_prompting(args: &[&str], input: &str, prompt: bool) -> Ran {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let mut input = input.as_bytes();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(
        &args,
        &|_| None,
        &mut Streams {
            input: &mut input,
            out: &mut out,
            err: &mut err,
            prompt,
        },
    );
    Ran {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

/// A fresh, empty directory for one test, under cargo's directory for test files.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, content: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path.to_str().unwrap().to_string()
}

fn real_gold() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/gold.tsv");
    assert!(path.is_file(), "CAUSE: {} is missing", path.display());
    path.to_str().unwrap().to_string()
}

/// A set the toy engine gets entirely right.
const TOY_PASSES: &str = "latin\tthai\ttags\n\
    kon\tคน\tuser,word\n\
    kraikinkai\tใครกินไก่\tmust,phrase\n\
    kunmae chop\tคุณแม่ ชอบ\tmust,phrase\n\
    narak\tน่ารัก\tmust,word\n\
    mai\tไหม\tstretch,particle\n";

/// A set where the toy engine misses one of two `must` cases and one `user` case.
const TOY_FAILS: &str = "latin\tthai\ttags\n\
    kon\tคน\tuser,word\n\
    krai\tไกล\tuser,word\n\
    narak\tน่ารัก\tmust,word\n\
    konpai\tก้นไป\tmust,phrase\n\
    zzz\tคน\tstretch,word\n";

#[test]
fn decode_lists_full_and_prefix_readings_with_costs_then_the_line() {
    let ran = kunchai(&["decode", "--toy", "kon", "kraikinkaizz", "dee"], "");
    assert_eq!(ran.code, EXIT_OK, "{}", ran.err);
    assert_eq!(
        ran.out,
        "\
kon  (left context unknown)
  full    1  คน  cost 0.00  kon=คน
  full    2  ก้น  cost 1.00  kon=ก้น
  full    3  ค้น  cost 2.00  kon=ค้น
kraikinkaizz  (after คน)
  no full reading: kept as typed
  prefix     ใคร  cost 0.00  krai=ใคร
  prefix     ไกล  cost 1.00  krai=ไกล
dee  (left context unknown)
  full    1  ดี  cost 0.00  dee=ดี
คน kraikinkaizz ดี
"
    );
    assert_eq!(ran.err, "");
}

#[test]
fn decode_shows_each_word_of_a_reading_with_its_letters() {
    let ran = kunchai(&["decode", "--toy", "kunmaechop"], "");
    assert!(
        ran.out
            .contains("  full    1  คุณแม่ชอบ  cost 0.00  kun=คุณ mae=แม่ chop=ชอบ\n"),
        "{}",
        ran.out
    );
    assert!(ran.out.ends_with("\nคุณแม่ชอบ\n"), "{}", ran.out);
}

#[test]
fn decode_keeps_what_is_not_a_buffer() {
    let ran = kunchai(&["decode", "--toy", "kon 2 kon"], "");
    assert_eq!(ran.code, EXIT_OK);
    assert!(
        ran.out.contains("2  (not given to the engine"),
        "{}",
        ran.out
    );
    assert!(ran.out.ends_with("\nคน 2 คน\n"), "{}", ran.out);
}

#[test]
fn repl_converts_each_line_until_the_input_ends() {
    let ran = kunchai(&["repl", "--toy"], "kon narak\n\nkraikinkai mai\r\nzzz kon");
    assert_eq!(ran.code, EXIT_OK, "{}", ran.err);
    assert_eq!(ran.out, "คน น่ารัก\n\nใครกินไก่ ไม่\nzzz คน\n");
}

#[test]
fn repl_prompts_only_when_asked_to() {
    let ran = kunchai_prompting(&["repl", "--toy"], "kon\n", true);
    assert_eq!(ran.out, "> คน\n> ");
}

#[test]
fn eval_reports_counts_per_class_and_kind_and_lists_what_was_not_first() {
    let dir = scratch("eval_reports");
    let gold = write(&dir, "gold.tsv", TOY_FAILS);
    let ran = kunchai(&["eval", "--toy", &gold], "");
    assert_eq!(ran.code, EXIT_OK, "{}", ran.err);
    assert_eq!(ran.err, "");
    let expected = format!(
        "\
{gold}: 5 cases, engine: toy

                 cases           first           top 3
class user           2       1   50.0%       2  100.0%
class must           2       1   50.0%       1   50.0%
class stretch        1       0    0.0%       0    0.0%
kind word            4       2   50.0%       3   75.0%
kind phrase          1       0    0.0%       0    0.0%
kind particle        0       0       -       0       -
kind name            0       0       -       0       -
all                  5       2   40.0%       3   60.0%

gates
  user first   1 of 2, needs every one: NOT MET
  must first   1 of 2 (50.0%), needs 85%: NOT MET
  must top 3   1 of 2 (50.0%), needs 95%: NOT MET

not first: 3 of 5 cases (line, tags, typed, expected, got)
  3\tuser,word\tkrai\tไกล\tใคร\t(in the first 3)
  5\tmust,phrase\tkonpai\tก้นไป\tคนไป
  6\tstretch,word\tzzz\tคน\tzzz
"
    );
    assert_eq!(ran.out, expected);
}

#[test]
fn eval_without_gate_exits_zero_even_when_the_gates_are_not_met() {
    let dir = scratch("eval_no_gate");
    let gold = write(&dir, "gold.tsv", TOY_FAILS);
    assert_eq!(kunchai(&["eval", "--toy", &gold], "").code, EXIT_OK);
}

#[test]
fn eval_gate_exits_one_and_says_which_gate_failed_by_how_much() {
    let dir = scratch("eval_gate_fails");
    let gold = write(&dir, "gold.tsv", TOY_FAILS);
    let ran = kunchai(&["eval", "--toy", "--gate", &gold], "");
    assert_eq!(ran.code, EXIT_GATE_NOT_MET);
    assert!(ran.out.contains("not first: 3 of 5 cases"), "{}", ran.out);
    assert_eq!(
        ran.err,
        "\
CAUSE: 1 of 2 `user` cases are not the first candidate; every one has to be. Not first: krai.
CAUSE: `must` cases are the first candidate 50.0% of the time (1 of 2); the gate is 85%, missed by 35.0 points (1 more case).
CAUSE: `must` cases are in the first three 50.0% of the time (1 of 2); the gate is 95%, missed by 45.0 points (1 more case).
"
    );
}

#[test]
fn eval_gate_exits_zero_when_the_gates_are_met() {
    let dir = scratch("eval_gate_passes");
    let gold = write(&dir, "gold.tsv", TOY_PASSES);
    let ran = kunchai(&["eval", "--toy", "--gate", &gold], "");
    assert_eq!(ran.code, EXIT_OK, "{}{}", ran.out, ran.err);
    assert_eq!(ran.err, "");
    assert!(
        ran.out
            .contains("user first   1 of 1, needs every one: met")
    );
    assert!(
        ran.out
            .contains("must first   3 of 3 (100.0%), needs 85%: met")
    );
    assert!(
        ran.out
            .contains("must top 3   3 of 3 (100.0%), needs 95%: met")
    );
    assert!(ran.out.contains("not first: 1 of 5 cases"), "{}", ran.out);
}

#[test]
fn eval_refuses_a_set_with_bad_lines_and_names_them() {
    let dir = scratch("eval_bad_gold");
    let gold = write(
        &dir,
        "gold.tsv",
        "latin\tthai\ttags\nkon\tคน\tuser,word\nnarak\tน่ารัก\nkrai\tใคร\tmust\n",
    );
    let ran = kunchai(&["eval", "--toy", &gold], "");
    assert_eq!(ran.code, EXIT_FAILED);
    assert_eq!(ran.out, "");
    assert!(ran.err.contains("has 2 bad lines"), "{}", ran.err);
    assert!(ran.err.contains("\n  line 3: "), "{}", ran.err);
    assert!(ran.err.contains("\n  line 4: "), "{}", ran.err);
}

#[test]
fn eval_runs_the_real_set() {
    let ran = kunchai(&["eval", "--toy", &real_gold()], "");
    assert_eq!(ran.code, EXIT_OK, "{}", ran.err);
    assert!(ran.out.contains("engine: toy"), "{}", ran.out);
    assert!(ran.out.contains("\nclass user          17 "), "{}", ran.out);
    assert!(ran.out.contains("\nnot first: "), "{}", ran.out);
}

#[test]
fn the_tone_measure_needs_the_real_engine_and_says_so_before_anything_is_printed() {
    let ran = kunchai(&["eval", "--toy", "--tones", &real_gold()], "");
    assert_ne!(ran.code, EXIT_OK);
    assert_eq!(ran.out, "");
    assert!(
        ran.err.contains("`--tones` needs the real engine"),
        "{}",
        ran.err
    );
}

#[test]
fn a_missing_file_is_an_error_not_a_crash() {
    let dir = scratch("missing_files");
    let nowhere = dir.join("nowhere").to_str().unwrap().to_string();

    let ran = kunchai(&["eval", "--toy", &nowhere], "");
    assert_eq!(ran.code, EXIT_FAILED);
    assert!(ran.err.contains("cannot read"), "{}", ran.err);

    let ran = kunchai(&["decode", "--lexicon", &nowhere, "kon"], "");
    assert_eq!(ran.code, EXIT_FAILED);
    assert!(ran.err.contains("cannot read"), "{}", ran.err);
    assert_eq!(ran.out, "");
}

#[test]
fn a_named_lexicon_that_is_not_a_lexicon_is_an_error() {
    let dir = scratch("bad_lexicon");
    let lexicon = write(&dir, "lexicon.bin", "this is not a lexicon");
    let ran = kunchai(&["decode", "--lexicon", &lexicon, "kon"], "");
    assert_eq!(ran.code, EXIT_FAILED);
    assert!(ran.err.contains(&lexicon), "{}", ran.err);
    assert_eq!(ran.out, "");

    let gold = write(&dir, "gold.tsv", TOY_PASSES);
    let refused = run_gates(Path::new(&lexicon), Path::new(&gold)).unwrap_err();
    assert!(refused.contains(&lexicon), "{refused}");
}

#[test]
fn run_gates_says_which_file_it_could_not_read() {
    let dir = scratch("run_gates_missing");
    let missing = dir.join("lexicon.bin");
    let gold = write(&dir, "gold.tsv", TOY_PASSES);
    let refused = run_gates(&missing, Path::new(&gold)).unwrap_err();
    assert!(refused.contains("cannot read"), "{refused}");
    assert!(refused.contains("lexicon.bin"), "{refused}");
}

#[test]
fn a_wrong_command_line_prints_what_is_wrong_and_the_usage() {
    for args in [&[][..], &["frobnicate"][..], &["decode"][..]] {
        let ran = kunchai(args, "");
        assert_eq!(ran.code, EXIT_FAILED, "{args:?}");
        assert!(ran.err.starts_with("kunchai: "), "{}", ran.err);
        assert!(ran.err.contains("usage:"), "{}", ran.err);
        assert_eq!(ran.out, "");
    }
}

#[test]
fn help_prints_the_usage_and_succeeds() {
    let ran = kunchai(&["--help"], "");
    assert_eq!(ran.code, EXIT_OK);
    for word in ["decode", "repl", "eval", "--lexicon", "--toy", "--gate"] {
        assert!(ran.out.contains(word), "{word} missing from the usage");
    }
}

/// The built binary, run in an empty directory with an environment that points every lexicon
/// search at that directory, so no lexicon can be found whatever is installed on the machine.
fn binary_with_no_lexicon(test: &str, args: &[&str]) -> std::process::Output {
    let dir = scratch(test);
    Command::new(env!("CARGO_BIN_EXE_kunchai"))
        .args(args)
        .current_dir(&dir)
        .env_clear()
        .env("HOME", &dir)
        .env("XDG_DATA_HOME", dir.join("data-home"))
        .env("XDG_DATA_DIRS", dir.join("data-dirs"))
        .output()
        .expect("the kunchai binary runs")
}

#[test]
fn with_no_lexicon_eval_reports_zero_and_says_why() {
    let output = binary_with_no_lexicon("binary_eval_no_lexicon", &["eval", &real_gold()]);
    let out = String::from_utf8(output.stdout).unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{err}");
    assert!(
        err.contains("kunchai: no lexicon found: build one with"),
        "{err}"
    );
    assert!(err.contains("data-home/kunchai/lexicon.bin"), "{err}");
    assert!(err.contains("data-dirs/kunchai/lexicon.bin"), "{err}");
    assert!(err.contains("\n  data/lexicon.bin\n"), "{err}");
    assert!(err.contains("nothing converts"), "{err}");
    assert!(out.contains("engine: none (no lexicon loaded)"), "{out}");
    assert!(
        out.contains("\nclass user          17       0    0.0%       0    0.0%\n"),
        "{out}"
    );
    assert!(out.contains("needs 85%: NOT MET"), "{out}");
}

#[test]
fn with_no_lexicon_the_gate_fails_and_names_the_missing_lexicon_first() {
    let output =
        binary_with_no_lexicon("binary_gate_no_lexicon", &["eval", "--gate", &real_gold()]);
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{err}");
    let causes: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("CAUSE: "))
        .collect();
    assert_eq!(causes.len(), 4, "{err}");
    assert!(
        causes[0].starts_with(
            "CAUSE: no lexicon was loaded, so nothing was converted: no lexicon found: build one"
        ),
        "{err}"
    );
    // The four listed as not met yet are excused; the other thirteen are not first either.
    assert!(causes[1].contains("13 of 17 `user` cases"), "{err}");
    assert!(causes[2].contains("missed by 85.0 points"), "{err}");
    assert!(causes[3].contains("missed by 95.0 points"), "{err}");
}

#[test]
fn with_no_lexicon_decode_keeps_the_words_as_typed() {
    let output = binary_with_no_lexicon("binary_decode_no_lexicon", &["decode", "kon", "narak"]);
    let out = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(out.ends_with("\nkon narak\n"), "{out}");
    assert!(out.contains("no full reading: kept as typed"), "{out}");
}

#[test]
fn the_binary_exits_two_on_a_wrong_command_line() {
    let output = binary_with_no_lexicon("binary_usage", &["decode"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr).unwrap().contains("usage:"));
}

#[test]
fn the_binary_reads_standard_input_in_repl() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = scratch("binary_repl");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kunchai"))
        .args(["repl", "--toy"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the kunchai binary runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all("kon narak\n".as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "คน น่ารัก\n");
}
