use anyplay_jobs::CancelToken;
use anyplay_probe::{CaptionFormat, Cue, CueReader, ToolSearch, cue_args, has_cue_text, read_cues};
use std::path::{Path, PathBuf};

fn read(format: CaptionFormat, dump: &str) -> Vec<Cue> {
    let mut r = CueReader::new(format);
    dump.lines().for_each(|l| r.push_line(l));
    r.finish()
}

/// The dump of one packet, as ffprobe writes it.
fn packet(pts: f64, duration: &str, data: &[u8]) -> String {
    let mut out = format!("[PACKET]\npts_time={pts:.6}\nduration_time={duration}\ndata=\n");
    for (i, row) in data.chunks(16).enumerate() {
        let mut hex = String::new();
        for (j, b) in row.iter().enumerate() {
            hex.push_str(&format!("{b:02x}"));
            if j % 2 == 1 {
                hex.push(' ');
            }
        }
        let ascii: String = row
            .iter()
            .map(|b| {
                if b.is_ascii_graphic() {
                    *b as char
                } else {
                    '.'
                }
            })
            .collect();
        out.push_str(&format!("{:08x}: {hex:<40} {ascii}\n", i * 16));
    }
    out + "\n[/PACKET]\n"
}

fn texts(cues: &[Cue]) -> Vec<&str> {
    cues.iter().map(|c| c.text.as_str()).collect()
}

#[test]
fn cue_reader_reads_srt_text_times_and_line_breaks() {
    let dump = packet(
        2.0,
        "1.500000",
        b"<i>Second</i> {\\an8}cue\r\nwith a < b line, and more",
    ) + &packet(0.5, "1.000000", b"First");
    let cues = read(CaptionFormat::Srt, &dump);
    assert_eq!(
        texts(&cues),
        ["First", "Second cue\nwith a < b line, and more"]
    );
    assert_eq!((cues[1].start, cues[1].end), (2.0, 3.5));
}

#[test]
fn cue_reader_takes_hex_by_column_not_by_the_text_beside_it() {
    // The text column of this packet looks like hex digits.
    let cues = read(
        CaptionFormat::Srt,
        &packet(0.0, "1.000000", b"cafe babe dead beef 0123"),
    );
    assert_eq!(texts(&cues), ["cafe babe dead beef 0123"]);
}

#[test]
fn cue_reader_strips_vtt_tags_and_entities() {
    let dump = packet(
        0.0,
        "1.000000",
        b"<v Ann>Tom &amp; <c.yellow>Sue</c></v> &lt;3",
    );
    assert_eq!(texts(&read(CaptionFormat::WebVtt, &dump)), ["Tom & Sue <3"]);
}

#[test]
fn cue_reader_reads_ass_dialogue_without_override_tags() {
    let dump = packet(
        1.0,
        "1.000000",
        b"0,0,Default,,0,0,0,,{\\pos(1,2)}One, two\\Nthree\\hfour{\\p1}m 0 0 l 1 1{\\p0}",
    );
    assert_eq!(
        texts(&read(CaptionFormat::Ass, &dump)),
        ["One, two\nthree four"]
    );
    assert_eq!(
        texts(&read(
            CaptionFormat::Ass,
            include_str!("fixtures/cues_ass.txt")
        )),
        ["POSITIONED CUE"]
    );
}

#[test]
fn cue_reader_reads_mov_text_and_drops_empty_samples() {
    let cues = read(
        CaptionFormat::MovText,
        include_str!("fixtures/cues_movtext.txt"),
    );
    assert_eq!(texts(&cues), ["FIRST CUE", "SECOND CUE", "THIRD CUE"]);
    assert_eq!((cues[0].start, cues[0].end), (0.5, 1.5));
}

#[test]
fn cue_reader_decodes_an_scc_file() {
    let cues = read(CaptionFormat::Scc, include_str!("fixtures/cues_scc.txt"));
    assert_eq!(cues.len(), 3, "{cues:?}");
    // The generated file has bytes with bad parity. The player's decoder shows exactly this.
    assert_eq!(texts(&cues), ["FIT █", "CO C", "ThIR█ █"]);
    // The erase command ends a cue.
    assert!((cues[0].start - 0.495).abs() < 1e-6 && (cues[0].end - 1.495).abs() < 1e-6);
}

/// Field 1 `cc_data` triples of 7-bit pairs, with the parity bit that 608 asks for.
fn cc(pairs: &[(u8, u8)]) -> Vec<u8> {
    let odd = |b: u8| {
        b | if b.count_ones().is_multiple_of(2) {
            0x80
        } else {
            0
        }
    };
    pairs
        .iter()
        .flat_map(|(a, b)| [0xfc, odd(*a), odd(*b)])
        .collect()
}

#[test]
fn cue_reader_follows_roll_up_captions() {
    // RU2, CR, PAC row 15, text; each control code twice.
    let line = |text: [(u8, u8); 2]| {
        let mut p = vec![
            (0x14, 0x25),
            (0x14, 0x25),
            (0x14, 0x2d),
            (0x14, 0x2d),
            (0x14, 0x70),
            (0x14, 0x70),
        ];
        p.extend(text);
        cc(&p)
    };
    let dump = packet(1.0, "1.000000", &line([(b'O', b'N'), (b'E', 0)]))
        + &packet(2.0, "1.000000", &line([(b'T', b'W'), (b'O', 0)]))
        + &packet(3.0, "1.000000", &line([(b'S', b'I'), (b'X', 0)]));
    let cues = read(CaptionFormat::Scc, &dump);
    assert_eq!(texts(&cues), ["ONE", "ONE\nTWO", "TWO\nSIX"]);
    assert_eq!(cues[2].end, 4.0);
}

#[test]
fn cue_reader_replaces_with_extended_characters_and_skips_channel_2() {
    let dump = packet(
        1.0,
        "1.000000",
        &cc(&[
            (0x14, 0x20),
            (0x14, 0x70),
            (b'E', 0),
            // É replaces the E before it.
            (0x12, 0x21),
            (b'T', 0),
            // Channel 2.
            (0x1c, 0x20),
            (b'N', b'O'),
            (0x14, 0x2f),
        ]),
    );
    assert_eq!(texts(&read(CaptionFormat::Scc, &dump)), ["ÉT"]);
}

#[test]
fn cue_reader_gives_a_cue_with_no_duration_the_next_start() {
    let dump = packet(0.0, "N/A", b"one") + &packet(4.0, "N/A", b"two");
    let cues = read(CaptionFormat::Srt, &dump);
    assert_eq!(cues[0].end, 4.0);
    assert!(cues[1].end.is_infinite());
}

#[test]
fn only_text_formats_have_cue_text() {
    let with: Vec<_> = CaptionFormat::ALL
        .into_iter()
        .filter(|f| has_cue_text(*f))
        .collect();
    assert_eq!(
        with,
        [
            CaptionFormat::Srt,
            CaptionFormat::MovText,
            CaptionFormat::Ass,
            CaptionFormat::WebVtt,
            CaptionFormat::Scc
        ]
    );
}

#[test]
fn cue_args_select_one_stream_and_end_with_the_file() {
    let args = cue_args(Path::new("a b.mkv"), Some(3));
    assert!(args.windows(2).any(|w| w == ["-select_streams", "3"]));
    assert_eq!(args.last().unwrap(), "a b.mkv");
    assert!(
        cue_args(Path::new("s.srt"), None)
            .windows(2)
            .any(|w| w == ["-select_streams", "s:0"])
    );
}

/// The app's own ffprobe must be able to dump every text track: it has no subtitle encoders.
#[test]
#[ignore = "long"]
fn cue_job_reads_every_text_caption_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let made = std::process::Command::new(env!("CARGO"))
        .args(["xtask", "gen-media", "--set", "captions"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(made.success(), "cargo xtask gen-media failed");
    let ffprobe = ToolSearch::from_process(None)
        .locate()
        .expect("cargo xtask deps");
    let cancel = CancelToken::new();
    use CaptionFormat::{Ass, MovText, Scc, Srt, WebVtt};
    for (file, stream, format, count) in [
        ("captions_srt.mkv", Some(1), Srt, 3),
        ("captions_two.mkv", Some(2), Srt, 3),
        ("captions_movtext.mp4", Some(1), MovText, 3),
        ("captions_ass.mkv", Some(1), Ass, 1),
        ("captions_vtt.vtt", None, WebVtt, 3),
        ("captions_scc.scc", None, Scc, 3),
    ] {
        let path = root.join("target/test-media").join(file);
        let cues = read_cues(&ffprobe, &path, stream, format, &cancel).unwrap();
        assert_eq!(cues.len(), count, "{file}: {cues:?}");
        assert!(cues.windows(2).all(|w| w[0].start <= w[1].start), "{file}");
    }
}

#[test]
fn cue_reader_takes_bad_parity_as_the_player_does() {
    let mut data = cc(&[
        (0x14, 0x20),
        (0x14, 0x70),
        (b'O', b'K'),
        (b'N', b'O'),
        (b'A', b'B'),
    ]);
    data.extend(cc(&[(0x14, 0x2f)]));
    // "NO" loses its second byte's parity, "AB" its first.
    data[11] ^= 0x80;
    data[13] ^= 0x80;
    let cues = read(CaptionFormat::Scc, &packet(1.0, "1.000000", &data));
    assert_eq!(texts(&cues), ["OK█B"]);
}

#[cfg(unix)]
fn failing_tool(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("failing_ffprobe");
    std::fs::write(&p, "#!/bin/sh\necho boom >&2\nexit 3\n").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[cfg(windows)]
fn failing_tool(dir: &Path) -> PathBuf {
    let p = dir.join("failing_ffprobe.cmd");
    std::fs::write(&p, "@echo off\r\necho boom 1>&2\r\nexit /b 3\r\n").unwrap();
    p
}

#[test]
fn cue_list_of_a_failing_tool_is_an_error_and_not_an_empty_list() {
    let dir = std::env::temp_dir().join(format!("anyplay-cues-failing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("input.bin");
    std::fs::write(&file, b"x").unwrap();
    let tool = failing_tool(&dir);
    let result = read_cues(&tool, &file, None, CaptionFormat::Srt, &CancelToken::new());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        result.unwrap_err(),
        anyplay_probe::ProbeError::Failed {
            code: Some(3),
            stderr: Some("boom".into())
        }
    );
}

#[test]
fn cue_reader_reads_utf16_mov_text() {
    // A byte order mark, then "\u{416}!" in UTF-16.
    let sample = [0, 6, 0xfe, 0xff, 0x04, 0x16, 0x00, 0x21];
    let cues = read(CaptionFormat::MovText, &packet(0.0, "1.000000", &sample));
    assert_eq!(texts(&cues), ["\u{416}!"]);
}

#[test]
fn cue_reader_follows_608_backspace_tab_and_paint_on() {
    let read = |pairs: &[(u8, u8)]| read(CaptionFormat::Scc, &packet(0.0, "1.000000", &cc(pairs)));
    // Pop-on: RCL, ENM, PAC row 15, text, EOC.
    let pop_on = |text: &[(u8, u8)]| {
        let mut p = vec![(0x14, 0x20), (0x14, 0x2e), (0x14, 0x70)];
        p.extend_from_slice(text);
        p.push((0x14, 0x2f));
        read(&p)
    };
    let backspace = pop_on(&[(b'A', b'B'), (0x14, 0x21), (b'C', 0)]);
    assert_eq!(texts(&backspace), ["AC"]);
    let tab = pop_on(&[(b'A', 0), (0x17, 0x22), (b'B', 0)]);
    assert_eq!(texts(&tab), ["A  B"]);
    // Paint-on (RDC) shows with no EOC.
    let paint_on = read(&[(0x14, 0x29), (0x14, 0x70), (b'H', b'I')]);
    assert_eq!(texts(&paint_on), ["HI"]);
}
