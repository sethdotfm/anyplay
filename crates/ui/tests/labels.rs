use anyplay_ui::labels;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn approved() -> BTreeSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("approved_words.txt");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Words of a label. Placeholders, numbers, units and symbols are not words.
/// Units are exempt from the word list.
const UNITS: &[&str] = &[
    "fps", "db", "dbfs", "lufs", "dbtp", "hz", "khz", "mb", "kb", "s", "lu", "cd", "mb/s", "kb/s",
    "cd/m2", "bit",
];

fn words(text: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().any(char::is_alphabetic) && !w.chars().any(|c| c.is_ascii_digit()))
        .map(str::to_lowercase)
        .filter(|w| !UNITS.contains(&w.as_str()))
        .collect()
}

#[test]
fn labels_use_approved_words() {
    let approved = approved();
    let mut bad = Vec::new();
    for (name, text) in labels::all() {
        for w in words(text) {
            if !approved.contains(&w) {
                bad.push(format!("{name} = {text:?}: {w}"));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "words not in approved_words.txt:\n{}",
        bad.join("\n")
    );
}

#[test]
fn no_label_says_measure() {
    for (name, text) in labels::all() {
        assert!(
            !text.to_lowercase().contains("measur"),
            "{name} = {text:?} uses the old word family"
        );
    }
    assert_eq!(labels::ANALYZE_FILE, "ANALYZE FILE");
    assert_eq!(labels::ANALYZED, "ANALYZED");
    assert_eq!(labels::ANALYSIS_FAILED, "ANALYSIS FAILED");
}

#[test]
fn approved_words_have_no_dead_entries() {
    let used: BTreeSet<String> = labels::all().flat_map(|(_, t)| words(t)).collect();
    let dead: Vec<_> = approved().difference(&used).cloned().collect();
    assert!(dead.is_empty(), "unused approved words: {dead:?}");
}

#[test]
fn word_splitter_ignores_placeholders_numbers_and_symbols() {
    assert_eq!(words("CH {n} NO SIGNAL"), ["ch", "no", "signal"]);
    assert_eq!(words("TRACKS {a}-{b}  \u{2009}  MONO"), ["tracks", "mono"]);
    assert_eq!(words("+1 FRAME"), ["frame"]);
    assert_eq!(words("TONE-MAPPED"), ["tone", "mapped"]);
}

fn upper(text: &str) -> bool {
    let mut depth = 0;
    text.chars().all(|c| match c {
        '{' => {
            depth += 1;
            true
        }
        '}' => {
            depth -= 1;
            true
        }
        _ => depth > 0 || c == c.to_uppercase().next().unwrap_or(c),
    })
}

#[test]
fn labels_are_uppercase_and_short() {
    for (name, text) in labels::BUTTONS {
        assert!(upper(text), "{name} is not uppercase");
        assert!(
            text.chars().count() <= 24,
            "{name} is longer than 24 characters"
        );
        assert!(!text.is_empty(), "{name} is empty");
    }
    for (name, text) in labels::STATES.iter().chain(labels::CAPTIONS) {
        if UNITS.contains(&text.to_lowercase().as_str()) {
            continue;
        }
        assert!(upper(text), "{name} is not uppercase");
    }
}

#[test]
fn labels_have_no_duplicate_names_or_stray_text() {
    let mut seen = BTreeSet::new();
    for (name, text) in labels::all() {
        assert!(seen.insert(name), "{name} is declared twice");
        // The separator carries its own spaces so that joins need no literal.
        if !name.starts_with("SEPARATOR") {
            assert_eq!(text, text.trim(), "{name} has outer spaces");
        }
        assert!(!text.contains('\u{2014}'), "{name} has an em dash");
    }
}

/// Words from the "Not used for this" column of SPEC 7.13. A word that is itself a label
/// (STOP, CLIP) is not listed.
const BANNED: &[&str] = &[
    "load",
    "import",
    "eject",
    "unload",
    "exit",
    "run",
    "start",
    "halt",
    "jump",
    "skip",
    "seek",
    "scan",
    "analyse",
    "calculate",
    "abort",
    "clear",
    "zero",
    "search",
    "filter",
    "export",
    "clip",
    "media",
    "silent",
    "dead",
    "over",
    "unknown",
    "n/a",
    "guessed",
    "default",
    "exact",
    "scanned",
];

/// Spec-sanctioned uses of a banned word with a different meaning: SPEC 4.3 and 7.8 name
/// these fields themselves.
const EXCEPTIONS: &[(&str, &str)] = &[
    ("start", "START TIMECODE"),
    ("start", "GO TO START"),
    ("start", "START"),
    ("scan", "SCAN"),
    // SPEC 7.13: EXIT is its own word, for the window with no session. CLOSE never reads exit.
    ("exit", "EXIT"),
    // CLIP is the label for a sample peak at the clip level.
    ("clip", "CH {n} CLIP"),
    ("clip", "CLIP"),
    // SPEC 7.13: LOAD reads a LUT file, CLEAR takes the LUT off. Neither is RESET or OPEN.
    ("load", "LOAD"),
    ("clear", "CLEAR"),
    // SPEC 7.3: the build has no commit record, not a file value that is missing.
    ("unknown", "UNKNOWN BUILD"),
    // SPEC 7.18: a caption track's DEFAULT flag, the file's disposition, never an assumed value.
    ("default", "DEFAULT"),
    // SPEC 7.18: a language code that the ISO 639 table does not hold, not a missing value.
    ("unknown", "UNKNOWN CODE"),
];

#[test]
fn labels_one_word_one_meaning() {
    let mut bad = Vec::new();
    for (name, text) in labels::all() {
        for w in words(text) {
            let allowed = EXCEPTIONS.iter().any(|(ew, et)| *ew == w && *et == text);
            if BANNED.contains(&w.as_str()) && !allowed {
                bad.push(format!("{name} = {text:?}: {w}"));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "words that SPEC 7.13 rules out:\n{}",
        bad.join("\n")
    );
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// String literals on a code line, without comments. Handles escapes, not raw strings.
fn literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if c == '\'' && prev != '\\' {
            // A char literal such as '"' must not open a string.
            let rest: String = chars.clone().take(2).collect();
            if rest.chars().nth(1) == Some('\'') {
                chars.next();
                chars.next();
                prev = ' ';
                continue;
            }
        }
        if c == '"' {
            let mut lit = String::new();
            while let Some(d) = chars.next() {
                if d == '\\' {
                    lit.push(d);
                    if let Some(e) = chars.next() {
                        lit.push(e);
                    }
                } else if d == '"' {
                    break;
                } else {
                    lit.push(d);
                }
            }
            out.push(lit);
        }
        prev = c;
    }
    out
}

/// A literal can show on screen when it has a letter outside `{...}` format fields.
fn user_visible(lit: &str) -> bool {
    let mut depth = 0;
    for c in lit.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            c if depth == 0 && c.is_alphabetic() => return true,
            _ => {}
        }
    }
    false
}

/// Lines where a literal names an id, a font, a style or a panic message, not screen text.
fn internal_use(line: &str) -> bool {
    [
        "Id::new(",
        "id_salt(",
        ".with(",
        "scope_id",
        "TextStyle::Name(",
        "expect(",
        "panic!(",
        "assert",
        "include_bytes!",
        "env!(",
        "#[",
    ]
    .iter()
    .any(|m| line.contains(m))
}

fn offenders(source: &str) -> Vec<String> {
    let code = source.split("#[cfg(test)]").next().unwrap_or("");
    code.lines()
        .enumerate()
        .filter(|(_, l)| !internal_use(l))
        .flat_map(|(n, l)| {
            literals(l)
                .into_iter()
                .filter(|lit| user_visible(lit))
                .map(move |lit| format!("line {}: {lit:?}", n + 1))
        })
        .collect()
}

#[test]
fn no_string_literals_in_panels() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    // theme.rs and fonts.rs hold font family and style names, which are not shown. testing.rs
    // holds synthetic file names and values for tests.
    // The whole path counts: a panel with one of these names is scanned.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let skip = ["labels.rs", "theme.rs", "fonts.rs", "testing.rs"].map(|f| src.join(f));
    for s in &skip {
        assert!(files.contains(s), "{} is gone", s.display());
    }
    assert!(files.contains(&src.join("panels").join("meters.rs")));
    let mut hits = Vec::new();
    for file in files.iter().filter(|f| !skip.contains(f)) {
        for o in offenders(&std::fs::read_to_string(file).unwrap()) {
            hits.push(format!("{}: {o}", file.display()));
        }
    }
    assert!(
        hits.is_empty(),
        "user-visible literals outside labels.rs:\n{}",
        hits.join("\n")
    );
}

#[test]
fn literal_scanner_finds_text_and_skips_internals() {
    assert_eq!(offenders("ui.label(\"OPEN\");").len(), 1);
    assert_eq!(offenders("format!(\"{n} dB\")").len(), 1);
    assert!(offenders("format!(\"{:.1}\")").is_empty());
    assert!(offenders("// \"comment\"").is_empty());
    assert!(offenders("Id::new(\"meters\")").is_empty());
    assert!(offenders("let q = '\"'; let n = 1;").is_empty());
    assert!(offenders("fn f() {}\n#[cfg(test)]\nmod t { fn g() { \"x\"; } }").is_empty());
}

#[test]
fn unit_labels_join_a_number_with_its_unit() {
    assert_eq!(labels::KHZ, "kHz");
    assert_eq!(labels::KBPS, "kb/s");
    assert_eq!(labels::with_unit(48, labels::KHZ), "48 kHz");
    assert_eq!(labels::with_unit("23.98", labels::FPS), "23.98 fps");
    assert_eq!(labels::channel_count(16), "16 CH");
}

/// The source of the `labels!` block and of the helpers after it.
fn labels_source() -> (String, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/labels.rs");
    // A Windows checkout can have CRLF line ends.
    let text = std::fs::read_to_string(path).unwrap().replace('\r', "");
    let (_, rest) = text.split_once("\nlabels! {\n").expect("the labels! block");
    let (block, helpers) = rest.split_once("\n}\n").expect("the end of the block");
    (block.to_owned(), helpers.to_owned())
}

#[test]
fn every_declared_label_is_checked() {
    let (block, _) = labels_source();
    let declared: BTreeSet<&str> = block
        .lines()
        .filter_map(|l| l.trim().split_once(" ="))
        .map(|(name, _)| name)
        .filter(|n| {
            n.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        })
        .collect();
    assert!(declared.len() > 100, "{}", declared.len());
    let checked: BTreeSet<&str> = labels::all().map(|(name, _)| name).collect();
    // A group that `all()` leaves out escapes the approved words and the banned words.
    assert_eq!(declared, checked);
}

#[test]
fn label_helpers_add_no_words_of_their_own() {
    let (_, helpers) = labels_source();
    // The letters of `\n` and `\u` are not text.
    let helpers = helpers.replace("\\n", "").replace("\\u", "");
    // The platform of the modifier keys, two layout names of FFmpeg, and the download pages.
    let allowed = ["\"macos\"", "\"mono\"", "\"stereo\"", "\"https://"];
    let bad: Vec<String> = offenders(&helpers)
        .into_iter()
        .filter(|o| !allowed.iter().any(|a| o.contains(a)))
        .collect();
    assert!(bad.is_empty(), "words that no word check reads: {bad:?}");
}
