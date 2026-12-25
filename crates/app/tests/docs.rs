//! The documentation in `site/docs` follows the code: each shortcut, setting and alarm has an
//! entry, and the shortcut table has no key that the app does not have.
//!
//! The lists here name every field and every variant with no `..`, so a new one does not compile
//! until it has a line here, and the test then fails until `site/docs` has its entry.

use anyplay_app::keys;
use anyplay_app::settings::Settings;
use anyplay_scopes::Band;
use anyplay_ui::labels as l;
use anyplay_ui::model::{CaptionSettings, EventKind, Fault, FaultKind, Level};
use anyplay_ui::panels::view_aids::band_text;
use std::path::Path;

fn page(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../site/docs")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The cells of each table row of a page, heads and rules left out.
fn rows(page: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = page.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|(i, line)| {
            line.starts_with('|')
                && !line.starts_with("| ---")
                && !lines.get(i + 1).is_some_and(|n| n.starts_with("| ---"))
        })
        .map(|(_, line)| {
            let line = line.trim_matches('|');
            line.split('|').map(|c| c.trim().to_owned()).collect()
        })
        .collect()
}

/// The headings of a page, at any level.
fn headings(page: &str) -> Vec<String> {
    page.lines()
        .filter_map(|line| line.strip_prefix('#'))
        .map(|line| line.trim_start_matches('#').trim().to_owned())
        .collect()
}

/// The keys of the app with each run of number keys as one row, as the page writes them.
fn shortcuts() -> Vec<(String, String)> {
    let alt = l::alt_modifier();
    let mut out = Vec::new();
    for row in keys::shortcut_rows() {
        let tenth = (1..=9).find(|n| row.what == l::jump_key(n * 10));
        let channel = (1..=10).find(|n| row.what == l::channel_key(*n));
        let entry = match (tenth, channel) {
            (Some(n), _) => {
                assert_eq!(row.keys, n.to_string());
                ("GO TO 10% to 90%".to_owned(), "1 to 9".to_owned())
            }
            (_, Some(n)) => {
                assert_eq!(row.keys, format!("{alt}+{}", n % 10));
                ("CHANNEL 1 to 10".to_owned(), format!("{alt}+1 to {alt}+0"))
            }
            _ => (row.what, row.keys),
        };
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    out.sort();
    out
}

#[test]
fn docs_list_each_shortcut_and_no_other() {
    let table = rows(&page("shortcuts.md"));
    let column = if cfg!(target_os = "macos") { 1 } else { 2 };
    let mut listed: Vec<(String, String)> = table
        .iter()
        .map(|r| (r[0].clone(), r[column].clone()))
        .filter(|(_, keys)| !keys.is_empty())
        .collect();
    listed.sort();
    assert_eq!(listed, shortcuts());
}

/// One runner sees one column, so this ties the two together.
#[test]
fn docs_give_the_same_shortcuts_for_both_systems() {
    for r in rows(&page("shortcuts.md")) {
        if r[2].is_empty() {
            assert_eq!(r[1], "Cmd+Ctrl+F", "only this key is for macOS alone");
            continue;
        }
        let windows = r[1].replace("Cmd", "Ctrl").replace("Option", "Alt");
        assert_eq!(windows, r[2], "{}", r[0]);
    }
}

/// The heading for each field of a struct. A field with no `=>` list does not compile.
macro_rules! fields {
    ($t:ident { $($field:ident => $heading:expr,)* }) => {{
        let $t { $($field: _,)* } = $t::default();
        vec![$((stringify!($field), $heading)),*]
    }};
}

#[test]
fn docs_have_an_entry_for_each_setting() {
    let mut want = fields!(Settings {
        play_on_open => l::PLAY_ON_OPEN,
        hardware_decode => l::HARDWARE_DECODE,
        audio_output => l::AUDIO_OUTPUT,
        right_width => "Column sizes",
        alpha_background => l::ALPHA_BACKGROUND,
        loudness_target => l::LOUDNESS_TARGET,
        custom_target => l::LOUDNESS_TARGET,
        theme => l::THEME,
        alpha_view => l::ALPHA_VIEW,
        scrub => l::SCRUB,
        smoothing => l::SMOOTH,
        ballistics => l::BALLISTICS,
        meter_height => "Column sizes",
        workspace => l::WORKSPACE,
        decklink => l::INSTALL_DECKLINK_PLUGIN,
        output => l::OUTPUT,
        ndi => l::INSTALL_NDI_PLUGIN,
        recent_streams => "The settings file",
        recent_files => "The settings file",
        lut_slots => l::LOG_TO_709,
        lut_slot_builtins => l::LOG_TO_709,
        captions => l::CAPTIONS_NAME,
    });
    want.extend(fields!(CaptionSettings {
        position => l::POSITION,
        size => l::SIZE,
        text => l::TEXT,
        hex => l::TEXT,
        box_on => l::BOX,
        box_opacity => l::BOX,
        outline => l::OUTLINE,
    }));
    // Rows of the panel that the settings file does not hold.
    want.extend([
        ("lut", l::LUT),
        ("portable", l::PORTABLE_SETTINGS),
        ("help", l::HELP),
        ("sections", l::PLAYBACK),
        ("sections", l::PICTURE),
        ("sections", l::AUDIO),
        ("sections", l::APPLICATION),
        ("sections", l::CAPTIONS_NAME),
        ("sections", l::WORKSPACE),
        ("sections", l::PLUGINS),
    ]);
    let have = headings(&page("settings.md"));
    for (field, heading) in want {
        assert!(
            have.iter().any(|h| h == heading),
            "site/docs/settings.md has no heading {heading:?} for `{field}`: {have:?}"
        );
    }
}

/// Fails with each text of `want` that the page does not have.
fn has_all(name: &str, want: &[&str]) {
    let page = page(name);
    let missing: Vec<_> = want.iter().filter(|w| !page.contains(**w)).collect();
    assert!(
        missing.is_empty(),
        "site/docs/{name} does not have {missing:?}"
    );
}

#[test]
fn docs_name_each_choice_of_the_workspace_and_the_luts() {
    let units = [l::DOCK, l::FLOAT, l::HIDE, l::RESTORE_DEFAULTS];
    has_all("settings.md", &units);
    has_all(
        "settings.md",
        &[l::LOAD, l::CLEAR, l::REPLACE, l::RESET_ALL],
    );
    has_all("index.md", &[l::UNIT_PLAYBACK, l::NO_ROOM]);
    let states = [l::APPLIED, l::NOT_AVAILABLE_NO_PICTURE, l::FAULT];
    has_all("color.md", &states);
}

#[test]
fn docs_have_the_rows_and_messages_of_the_camera_panel() {
    let table = rows(&page("cameras.md"));
    let rows = [l::DEVICE, l::SIZE, l::FRAME_RATE, l::TAB_COLOR, l::AUDIO_IN];
    let messages = [
        l::NO_SOURCE_FOUND,
        l::DEVICE_LIST_FAILED,
        l::DEVICE_DISCONNECTED,
        l::IN_USE,
        l::NOT_LISTED,
        l::CARD_CANNOT_PLAY,
    ];
    for name in rows.iter().chain(&messages) {
        assert!(
            table.iter().any(|r| r[0] == *name),
            "site/docs/cameras.md has no row for {name}"
        );
    }
    let was = l::was("");
    has_all("cameras.md", &[was.trim(), l::APPLY, l::NO_AUDIO, l::MODE]);
}

#[test]
fn docs_have_each_band_of_false_color_and_each_choice_of_peaking() {
    let page = page("picture.md");
    for band in Band::ALL {
        // The legend has "SKIN 52-60" and "CLIPPED 99+", the text "SKIN 52 to 60" and "from 99".
        let legend = band_text(band);
        let (name, ire) = legend.rsplit_once(' ').unwrap();
        let text = match ire.strip_suffix('+') {
            Some(from) => format!("{name} from {from}"),
            None => format!("{name} {}", ire.replace('-', " to ")),
        };
        assert!(page.contains(&text), "site/docs/picture.md has no {text:?}");
    }
    let colors = [l::PEAK_RED, l::PEAK_GREEN, l::PEAK_BLUE, l::PEAK_YELLOW];
    has_all("picture.md", &colors);
    has_all("picture.md", &[l::PEAK_LOW, l::PEAK_MID, l::PEAK_HIGH]);
}

/// The app carries the pictures, and a reader who cannot see one needs its text.
#[test]
fn docs_pictures_have_a_text_and_are_small() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/docs");
    let mut used = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(&docs).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for part in text.split("![").skip(1) {
            let (alt, rest) = part.split_once("](").unwrap();
            let (file, _) = rest.split_once(')').unwrap();
            assert!(alt.len() > 20, "{}: {file} has no text", path.display());
            assert!(docs.join(file).is_file(), "{}: no {file}", path.display());
            used.insert(file.trim_start_matches("images/").to_owned());
        }
    }
    let mut total = 0;
    for entry in std::fs::read_dir(docs.join("images")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        assert!(used.contains(&name), "no page shows images/{name}");
        total += entry.metadata().unwrap().len();
    }
    assert!(total < 400_000, "the pictures have {total} bytes");
}

/// A heading in capitals is the text of a control, so it must be a label of the app.
#[test]
fn docs_name_no_setting_that_is_gone() {
    let all: Vec<&str> = l::all().map(|(_, text)| text).collect();
    for h in headings(&page("settings.md")) {
        if h.chars().any(char::is_lowercase) {
            continue;
        }
        assert!(all.contains(&h.as_str()), "{h:?} is not a label");
    }
}

/// One value for each variant of an enum. A variant that is not here does not compile.
macro_rules! each {
    ($t:ident { $($v:ident $(($arg:expr))?,)* }) => {{
        fn _every_variant(v: &$t) {
            match v { $($t::$v { .. } => {})* }
        }
        vec![$($t::$v $(($arg))?),*]
    }};
}

#[test]
fn docs_have_an_entry_for_each_alarm() {
    let states = each!(FaultKind {
        ChNoSignal(1), ChClip(1), TruePeak, ColorAssumed, ColorConflict, ColorOverride,
        FramesMissingInFile, DecodeError,
        CannotPlayThisFile, FileNotFound, CannotReadFile, CannotOpenMode("mode".into()), NoSignal,
        StatsNotAvailable, AnalysisFailed, CameraDisconnected, NoCameraPermission,
        NoAudioInputPermission, NoAudioOutput, MoreThan32Channels(1), OneFileOnly, AlphaNotDecoded,
        SettingsNotSaved,
    });
    let mut want: Vec<(String, Level)> = states
        .into_iter()
        .map(|kind| {
            let fault = Fault::new(kind);
            // The number in the text changes, so the entry has the name only.
            let label = fault.label().replace("CH 1", "CH n");
            let name = label.split(". ").next().unwrap_or_default().to_owned();
            (name, fault.level())
        })
        .collect();
    let events = each!(EventKind {
        Clip,
        TruePeak,
        NoSignal,
        FramesMissingInFile,
        PlayerDroppedFrames,
        DecodeError,
        OutOfTarget,
        StreamNoSignal,
    });
    want.extend(events.into_iter().map(|e| {
        let name = match e {
            EventKind::Clip => "CH n CLIP",
            EventKind::NoSignal => "CH n NO SIGNAL",
            EventKind::TruePeak => l::TRUE_PEAK_WARNING,
            EventKind::FramesMissingInFile => l::FRAMES_MISSING_IN_FILE,
            EventKind::PlayerDroppedFrames => l::PLAYER_DROPPED_FRAMES,
            EventKind::DecodeError => l::DECODE_ERROR,
            EventKind::OutOfTarget => l::OUT_OF_TARGET,
            EventKind::StreamNoSignal => l::NO_SIGNAL,
        };
        (name.to_owned(), e.level())
    }));
    let table = rows(&page("alarms.md"));
    for (name, level) in want {
        let row = table
            .iter()
            .find(|r| r[0] == name)
            .unwrap_or_else(|| panic!("site/docs/alarms.md has no row for {name}"));
        // The two messages of the top bar have no level column.
        if row.len() > 2 {
            let level = match level {
                Level::Warning => "Warning",
                Level::Caution => "Caution",
                Level::Info => "Information",
            };
            assert_eq!(row[1], level, "{name}");
        }
    }
}
