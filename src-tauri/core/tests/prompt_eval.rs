use std::collections::HashSet;
use std::path::Path;

use talksify_core::TextCleaner;

// STT chunks, phrases the output must contain, phrases it must not.
type EvalCase = (
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

/// Finds spoken words that the cleaned text lost, skipping fillers and counting words.
struct WordCheck {
    skipped: HashSet<&'static str>,
    seen: HashSet<String>,
    dropped: Vec<String>,
    checked: usize,
    cases: &'static [EvalCase],
}

impl Default for WordCheck {
    fn default() -> Self {
        Self {
            skipped: [
                "um", "umm", "uh", "uhh", "uhm", "erm", "er", "hmm", "hm", "mm", "mhm", "1", "2",
                "3", "4", "5", "one", "two", "three", "four", "five", "first", "second", "third",
                "fourth", "fifth",
            ]
            .into_iter()
            .collect(),
            seen: HashSet::new(),
            dropped: Vec::new(),
            checked: 0,
            cases: &[
                (
                    &[
                        "So the plan is.",
                        "One, we refactor the parser. Two, we add more tests.",
                        "Three, we ship it on Friday.",
                    ],
                    &["1. ", "\n2. ", "\n3. "],
                    &[],
                ),
                (
                    &[
                        "There are a few things we need to buy.",
                        "Milk, eggs, bread, and coffee.",
                    ],
                    &["- milk", "\n- eggs", "\n- bread", "\n- coffee"],
                    &[],
                ),
                (
                    &[
                        "So these are small text improvements that are rewrites, but they're not.",
                        "Complete rewrites if that makes any sense.",
                    ],
                    &["not complete rewrites"],
                    &[],
                ),
                (
                    &[
                        "The problem is this.",
                        "The build takes way too long on CI.",
                    ],
                    &["this: the build"],
                    &[],
                ),
                (
                    &["What time is the meeting tomorrow?"],
                    &["what time is the meeting tomorrow?"],
                    &[],
                ),
                (
                    &["Um, I think we should, uh, push the release to Monday."],
                    &["i think we should push the release to monday"],
                    &["um", "uh"],
                ),
                (
                    &[
                        "Uh so the instructions must be clear,",
                        "um it needs to remove uh uh things that are not words.",
                    ],
                    &[
                        "so the instructions must be clear",
                        "remove things that are not words",
                    ],
                    &[" uh", "um "],
                ),
                (
                    &[
                        "The tests pass locally, but on the.",
                        "Build server they time out.",
                    ],
                    &["on the build server"],
                    &[],
                ),
                (
                    &["I still have to fix the login bug, the slow search, and the broken export."],
                    &["fix the login bug, the slow search, and the broken export"],
                    &["\n- "],
                ),
                (
                    &[
                        "Interesting. Uh",
                        "Maybe we can now also",
                        "Fix the following. Move the overlay to the bottom of the screen. Make the \
                         overlay show a volumeter instead of the listening blinking thing.",
                        "and hopefully the overlay doesn't really interact with the rest of the page.",
                    ],
                    &[
                        "interesting",
                        "maybe we can now also fix the following",
                        "really interact",
                    ],
                    &[" uh "],
                ),
            ],
        }
    }
}

fn split_words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

impl WordCheck {
    /// Whether more than 8.5% of `input` is missing from `output`.
    fn over_cut(&mut self, input: &str, output: &str) -> bool {
        self.seen.clear();
        self.seen.extend(split_words(output));
        self.dropped.clear();
        self.checked = 0;
        for word in split_words(input) {
            if self.skipped.contains(word.as_str()) {
                continue;
            }
            self.checked += 1;
            if !self.seen.contains(&word) {
                self.dropped.push(word);
            }
        }
        self.dropped.len() * 200 > self.checked * 17
    }

    fn evaluate(&mut self, cleaner: &TextCleaner) -> Vec<String> {
        let mut failures = Vec::new();
        let mut missing: Vec<&&str> = Vec::new();
        let mut present: Vec<&&str> = Vec::new();
        for (chunks, must, must_not) in self.cases {
            let input = chunks.join(" ");
            let start = std::time::Instant::now();
            let out = cleaner.clean(&input);
            let elapsed = start.elapsed();
            let lower = out.to_lowercase();
            let over_cut = self.over_cut(&input, &out);
            println!(
                "IN:  {input}\nOUT: {out}\n({elapsed:?}, dropped {:?})\n",
                self.dropped
            );
            missing.clear();
            missing.extend(must.iter().filter(|m| !lower.contains(**m)));
            present.clear();
            present.extend(must_not.iter().filter(|m| lower.contains(**m)));
            if !missing.is_empty() || !present.is_empty() || over_cut {
                failures.push(format!(
                    "{out:?}\n  missing {missing:?}\n  unwanted {present:?}\n  dropped {}/{} {:?}",
                    self.dropped.len(),
                    self.checked,
                    self.dropped
                ));
            }
        }
        failures
    }
}

#[test]
fn word_check_enforces_eight_point_five_percent_boundary() {
    let mut check = WordCheck::default();
    let words: Vec<_> = (0..200).map(|n| format!("lexeme{n}")).collect();
    for (checked, dropped, over_cut) in [
        (0, 0, false),
        (12, 1, false),
        (11, 1, true),
        (200, 17, false),
        (200, 18, true),
        (12, 0, false),
    ] {
        let input = words[..checked].join(" ");
        let output = words[dropped..checked].join(" ");
        assert_eq!(
            check.over_cut(&input, &output),
            over_cut,
            "{dropped}/{checked}"
        );
        assert_eq!(check.checked, checked);
        assert_eq!(check.dropped.len(), dropped);
    }
}

// At most 8.5% of spoken words may be dropped.
#[test]
#[ignore = "loads the bundled LLM; run with --ignored --nocapture"]
fn clean_prompt_eval() {
    let models = std::env::var_os("LLM_EVAL_MODELS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../models"),
        std::path::PathBuf::from,
    );
    let cleaner = TextCleaner::try_new(&models)
        .unwrap_or_else(|e| panic!("LLM failed to load from {}: {e}", models.display()));
    assert!(
        cleaner.is_ready(),
        "LLM failed to load from {}",
        models.display()
    );

    let mut check = WordCheck::default();
    let failures = check.evaluate(&cleaner);
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n{}",
        failures.len(),
        check.cases.len(),
        failures.join("\n")
    );
}
