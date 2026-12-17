//! Audio track facts: title, language, flags and the group rule of the AUDIO tab.

use anyplay_probe::{AudioItem, Language, MediaInfo, Track, audio_items, parse_ffprobe};
use serde_json::{Value, json};

/// One audio stream. `extra` adds or replaces fields.
fn stream(index: u32, extra: Value) -> Value {
    let mut s = json!({
        "index": index,
        "codec_type": "audio",
        "codec_name": "pcm_s24le",
        "sample_rate": "48000",
        "channels": 1,
        "channel_layout": "mono",
        "bits_per_sample": 24,
    });
    for (k, v) in extra.as_object().unwrap() {
        s[k] = v.clone();
    }
    s
}

fn media(streams: Vec<Value>) -> MediaInfo {
    let text = json!({"streams": streams, "format": {"format_name": "matroska,webm"}}).to_string();
    parse_ffprobe(&text).unwrap()
}

fn audio(m: &MediaInfo) -> Vec<&Track> {
    m.audio_tracks().collect()
}

fn monos(n: u32) -> Vec<Value> {
    (0..n).map(|i| stream(i, json!({}))).collect()
}

#[test]
fn probe_reads_audio_language_title_and_flags() {
    let m = media(vec![
        stream(
            0,
            json!({"channels": 2, "channel_layout": "stereo",
                "tags": {"language": "eng", "title": "English"},
                "disposition": {"default": 1, "forced": 0}}),
        ),
        stream(
            1,
            json!({"channels": 2, "channel_layout": "stereo",
                "tags": {"language": "fre", "title": "Francais"},
                "disposition": {"default": 0, "forced": 1}}),
        ),
        stream(2, json!({"tags": {"language": "und"}})),
        stream(3, json!({"tags": {"language": "xx-YY"}})),
    ]);
    let t = audio(&m);
    assert_eq!(t[0].title(), Some("English"));
    assert_eq!(
        t[0].language(),
        Language::Named {
            code: "eng".into(),
            name: "English"
        }
    );
    assert!(t[0].flags().default && !t[0].flags().forced);
    assert_eq!(t[1].title(), Some("Francais"));
    assert_eq!(
        t[1].language(),
        Language::Named {
            code: "fre".into(),
            name: "French"
        }
    );
    assert!(!t[1].flags().default && t[1].flags().forced);
    assert_eq!(t[2].language(), Language::Undefined);
    assert_eq!(t[2].title(), None);
    assert_eq!(t[3].language(), Language::UnknownCode("xx-YY".into()));
    // No disposition: both flags off.
    assert!(!t[3].flags().default && !t[3].flags().forced);
}

#[test]
fn probe_ignores_handler_name_as_a_title() {
    let m = media(vec![
        stream(0, json!({"tags": {"handler_name": "SoundHandler"}})),
        stream(1, json!({"tags": {"title": "  "}})),
    ]);
    let t = audio(&m);
    assert_eq!(t[0].title(), None);
    assert_eq!(t[1].title(), None, "an empty title is no title");
}

#[test]
fn audio_group_needs_four_like_mono_tracks() {
    let m = media(monos(3));
    assert_eq!(
        audio_items(&audio(&m)),
        [
            AudioItem::Track(0),
            AudioItem::Track(1),
            AudioItem::Track(2)
        ]
    );
    let m = media(monos(4));
    assert_eq!(
        audio_items(&audio(&m)),
        [AudioItem::Group { first: 0, last: 3 }]
    );
    let m = media(monos(16));
    assert_eq!(
        audio_items(&audio(&m)),
        [AudioItem::Group { first: 0, last: 15 }]
    );
    // Stereo tracks never group.
    let stereo: Vec<Value> = (0..5)
        .map(|i| stream(i, json!({"channels": 2, "channel_layout": "stereo"})))
        .collect();
    let m = media(stereo);
    assert_eq!(audio_items(&audio(&m)).len(), 5);
}

#[test]
fn audio_group_breaks_on_codec_rate_depth_or_language_change() {
    for odd in [
        json!({"codec_name": "pcm_s16le"}),
        json!({"sample_rate": "44100"}),
        json!({"bits_per_sample": 16}),
        json!({"tags": {"language": "eng"}}),
        json!({"channels": 2, "channel_layout": "stereo"}),
    ] {
        // Four like tracks, one odd one, then three like tracks.
        let mut s = monos(8);
        s[4] = stream(4, odd.clone());
        let m = media(s);
        assert_eq!(
            audio_items(&audio(&m)),
            [
                AudioItem::Group { first: 0, last: 3 },
                AudioItem::Track(4),
                AudioItem::Track(5),
                AudioItem::Track(6),
                AudioItem::Track(7),
            ],
            "{odd}"
        );
    }
    // `und` and no tag are the same language.
    let mut s = monos(4);
    s[2] = stream(2, json!({"tags": {"language": "und"}}));
    assert_eq!(audio_items(&audio(&media(s))).len(), 1);
}

#[test]
fn audio_group_never_reorders_tracks() {
    // Like tracks on both sides of a stereo track stay apart, in file order.
    let mut s = monos(9);
    s[4] = stream(4, json!({"channels": 2, "channel_layout": "stereo"}));
    let items = audio_items(&audio(&media(s)));
    assert_eq!(
        items,
        [
            AudioItem::Group { first: 0, last: 3 },
            AudioItem::Track(4),
            AudioItem::Group { first: 5, last: 8 },
        ]
    );
    let order: Vec<usize> = items
        .iter()
        .flat_map(|i| match *i {
            AudioItem::Track(t) => t..=t,
            AudioItem::Group { first, last } => first..=last,
        })
        .collect();
    assert_eq!(order, (0..9).collect::<Vec<_>>());
}
