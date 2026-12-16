//! `decoders.txt` is the decoder list of the pinned build. This test reads the build itself.

use std::process::Command;

/// `ffprobe -decoders` reduced to `kind decoder codec` lines, as `decoders.txt` holds them.
fn reduce(listing: &str) -> Vec<String> {
    let body = listing.split("\n ------").nth(1).unwrap_or("");
    let mut out: Vec<String> = body
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let (flags, name) = (it.next()?, it.next()?);
            let kind = flags.chars().next().filter(|c| "VAS".contains(*c))?;
            let rest: Vec<&str> = it.collect();
            let codec = rest
                .join(" ")
                .rsplit_once("(codec ")
                .and_then(|(_, c)| c.strip_suffix(')'))
                .map(str::to_owned)
                .unwrap_or_else(|| name.to_owned());
            Some(format!("{kind} {name} {codec}"))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn reduce_reads_the_listing() {
    let text =
        "Decoders:\n V..... = Video\n ------\n V....D h264  H.264\n A....D dca  DCA (codec dts)\n";
    assert_eq!(reduce(text), ["A dca dts", "V h264 h264"]);
}

#[test]
#[ignore = "long"]
fn decoder_list_is_read_from_the_build() {
    let ffprobe = anyplay_probe::locate_ffprobe(None).expect("ffprobe: run `cargo xtask deps`");
    let out = Command::new(&ffprobe)
        .args(["-hide_banner", "-decoders"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let built = reduce(&String::from_utf8_lossy(&out.stdout));
    assert!(
        built.len() > 400,
        "listing not parsed: {} lines",
        built.len()
    );
    let mut committed: Vec<String> = anyplay_probe::build_decoders()
        .iter()
        .map(|d| format!("{} {} {}", d.kind, d.decoder, d.codec))
        .collect();
    committed.sort();
    // A hardware-only decoder never shows: the build has no autodetected libraries.
    if built != committed {
        let new: Vec<_> = built.iter().filter(|l| !committed.contains(l)).collect();
        let gone: Vec<_> = committed.iter().filter(|l| !built.contains(l)).collect();
        panic!(
            "decoders.txt is out of date. In the build only: {new:?}. In the file only: {gone:?}"
        );
    }
}
