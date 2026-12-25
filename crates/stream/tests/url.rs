use anyplay_stream::{
    DEFAULT_SRT_LATENCY_MS, Passphrase, Protocol, RtspTransport, SrtMode, StreamError, StreamSpec,
};

fn parse(url: &str) -> StreamSpec {
    StreamSpec::parse(url).unwrap_or_else(|e| panic!("{url}: {e}"))
}

#[test]
fn srt_url_parses_caller_and_listener() {
    let s = parse("srt://10.0.0.5:9000");
    assert_eq!(s.protocol, Protocol::Srt);
    assert_eq!((s.host.as_str(), s.port), ("10.0.0.5", 9000));
    assert_eq!(s.srt_mode, SrtMode::Caller);
    assert_eq!(s.srt_latency_ms, DEFAULT_SRT_LATENCY_MS);

    // No host is a listener, as in srt-live-transmit.
    let s = parse("srt://:9000");
    assert_eq!(s.srt_mode, SrtMode::Listener);
    assert_eq!(s.host, "0.0.0.0");

    let s = parse("srt://0.0.0.0:9001");
    assert_eq!(s.srt_mode, SrtMode::Listener);

    let s = parse("srt://192.168.1.2:9000?mode=listener");
    assert_eq!(s.srt_mode, SrtMode::Listener);
    let s = parse("SRT://example.com:9000?mode=caller");
    assert_eq!(s.srt_mode, SrtMode::Caller);
    assert_eq!(s.host, "example.com");

    // An SRT URL needs a port.
    assert!(matches!(
        StreamSpec::parse("srt://example.com"),
        Err(StreamError::NoPort)
    ));
    // Rendezvous is not supported.
    assert!(matches!(
        StreamSpec::parse("srt://h:1?mode=rendezvous"),
        Err(StreamError::BadValue { .. })
    ));
}

#[test]
fn srt_url_reads_latency_stream_id_and_passphrase() {
    let s = parse(
        "srt://h:9000?latency=250&streamid=%23!::r=live/cam1&passphrase=correct%20horse%20battery",
    );
    assert_eq!(s.srt_latency_ms, 250);
    assert_eq!(s.srt_stream_id.as_deref(), Some("#!::r=live/cam1"));
    assert_eq!(
        s.srt_passphrase.as_ref().map(Passphrase::expose),
        Some("correct horse battery")
    );
    // srt-live-transmit and FFmpeg spell the stream ID both ways.
    let s = parse("srt://h:9000?streamid=a&pbkeylen=16");
    assert_eq!(s.srt_stream_id.as_deref(), Some("a"));
    let s = parse("srt://h:9000?stream_id=b");
    assert_eq!(s.srt_stream_id.as_deref(), Some("b"));

    // SRT takes a passphrase of 10 to 79 characters.
    assert!(matches!(
        StreamSpec::parse("srt://h:9000?passphrase=short"),
        Err(StreamError::BadPassphrase)
    ));
    assert!(matches!(
        StreamSpec::parse("srt://h:9000?latency=abc"),
        Err(StreamError::BadValue { .. })
    ));
    assert!(matches!(
        StreamSpec::parse("srt://h:9000?latency=70000"),
        Err(StreamError::BadValue { .. })
    ));
}

#[test]
fn rtsp_url_parses_with_udp_and_tcp() {
    let s = parse("rtsp://cam.local/stream1");
    assert_eq!(s.protocol, Protocol::Rtsp);
    assert_eq!(s.port, 554);
    assert_eq!(s.path, "/stream1");
    assert_eq!(s.rtsp_transport, RtspTransport::Tcp);
    let s = parse("rtsp://10.1.1.1:8554/live?rtsp_transport=udp");
    assert_eq!(s.rtsp_transport, RtspTransport::Udp);
    assert_eq!(s.port, 8554);
    // The query that AnyPlay reads is not part of the URL that mpv opens.
    assert_eq!(s.player_url(), "rtsp://10.1.1.1:8554/live");
    let s = parse("rtsp://user:pw@10.1.1.1/live?x=1");
    assert_eq!(s.player_url(), "rtsp://user:pw@10.1.1.1:554/live?x=1");
    assert_eq!(s.display_url(), "rtsp://user@10.1.1.1:554/live?x=1");
}

#[test]
fn rtmp_url_parses_pull_and_listen() {
    let s = parse("rtmp://live.example.com/app/key");
    assert_eq!(s.protocol, Protocol::Rtmp);
    assert_eq!(s.port, 1935);
    assert!(!s.listen);
    assert_eq!(s.player_url(), "rtmp://live.example.com:1935/app/key");
    let s = parse("rtmps://live.example.com/app/key");
    assert_eq!((s.protocol, s.port), (Protocol::Rtmps, 443));
    let s = parse("rtmp://0.0.0.0:1936/app");
    assert!(s.listen);
    let s = parse("rtmp://127.0.0.1:1937/app?listen=1");
    assert!(s.listen);
    assert_eq!(s.player_url(), "rtmp://127.0.0.1:1937/app");
    // An RTMP URL needs an application name.
    assert!(matches!(
        StreamSpec::parse("rtmp://h"),
        Err(StreamError::NoPath)
    ));
    // TLS has no listen mode in FFmpeg.
    assert!(StreamSpec::parse("rtmps://0.0.0.0/app").is_err());
}

#[test]
fn bad_stream_url_gives_a_reason() {
    for (url, want) in [
        ("", StreamError::Empty),
        ("   ", StreamError::Empty),
        (
            "http://example.com/a.m3u8",
            StreamError::Protocol("http".into()),
        ),
        ("example.com:9000", StreamError::NoProtocol),
        ("srt://h:99999", StreamError::BadPort),
        ("srt://h:0", StreamError::BadPort),
        ("rtsp://", StreamError::NoHost),
        (
            "srt://h:9000?mode=caller&mode=listener",
            StreamError::Repeated("mode".into()),
        ),
    ] {
        let e = StreamSpec::parse(url).expect_err(url);
        assert_eq!(e, want, "{url}");
        // Each reason is one line of plain words for the panel.
        let text = e.to_string();
        assert!(!text.is_empty() && !text.contains('\n'), "{url}: {text}");
    }
}

#[test]
fn passphrase_is_masked_in_display_and_debug() {
    let s = parse("srt://h:9000?passphrase=correct%20horse%20battery&streamid=x");
    for text in [
        format!("{s:?}"),
        format!("{:?}", s.srt_passphrase),
        s.srt_passphrase.as_ref().unwrap().to_string(),
        s.display_url(),
        s.recent_url(),
        s.player_url(),
    ] {
        assert!(!text.contains("correct"), "{text}");
        assert!(!text.contains("horse"), "{text}");
    }
    assert_eq!(s.srt_passphrase.as_ref().unwrap().masked(), "••••••••");
    // A parse error never echoes the passphrase either.
    let e = StreamSpec::parse("srt://h:9000?passphrase=sekret").unwrap_err();
    assert!(!e.to_string().contains("sekret"));
    assert!(!format!("{e:?}").contains("sekret"));
}

#[test]
fn recent_urls_never_hold_a_passphrase() {
    let s = parse("srt://h:9000?mode=listener&passphrase=correct%20horse%20battery&latency=300");
    let recent = s.recent_url();
    assert_eq!(recent, "srt://h:9000?mode=listener&latency=300");
    // The recent URL opens the same stream once the operator types the passphrase again.
    let back = parse(&recent);
    assert_eq!(back.srt_mode, SrtMode::Listener);
    assert_eq!(back.srt_latency_ms, 300);
    assert!(back.srt_passphrase.is_none());

    // The list: newest first, no repeats, at most ten, and a stored passphrase is removed.
    let mut list = anyplay_stream::RecentUrls::default();
    for i in 0..12 {
        list.push(&parse(&format!("srt://h:{}", 9000 + i)));
    }
    list.push(&parse("srt://h:9005?passphrase=correct%20horse%20battery"));
    assert_eq!(list.urls().len(), 10);
    assert_eq!(list.urls()[0], "srt://h:9005");
    assert_eq!(
        list.urls().iter().filter(|u| *u == "srt://h:9005").count(),
        1
    );
    let loaded = anyplay_stream::RecentUrls::from_saved(vec![
        "srt://h:1?passphrase=correct%20horse%20battery".into(),
        "not a url".into(),
    ]);
    assert_eq!(loaded.urls(), ["srt://h:1"]);
}

/// A server checks the query of a pull URL as it is: names keep their case, values their bytes.
#[test]
fn rtsp_and_rtmp_queries_reach_the_player_unchanged() {
    for url in [
        "rtmp://live.example.com:1935/app/cam?txSecret=ab12&txTime=5F",
        "rtmp://live.example.com:1935/app/cam?sign=a+b",
        "rtsp://10.0.0.1:554/live?token",
        "rtsp://10.0.0.1:554/live?track=1&track=2",
    ] {
        let player = StreamSpec::parse(url).map(|s| s.player_url());
        assert_eq!(player.as_deref(), Ok(url));
    }
}

#[test]
fn a_query_never_carries_a_line_break_to_the_server() {
    let s = parse("rtsp://10.0.0.1/live?a=1\r\nb: 2");
    assert_eq!(s.player_url(), "rtsp://10.0.0.1:554/live?a=1%0D%0Ab:%202");
}

#[test]
fn a_listener_stays_a_listener_in_the_recent_list() {
    for (url, listens) in [
        ("srt://:9000", true),
        ("srt://10.0.0.5:9000?mode=listener", true),
        ("srt://10.0.0.5:9000", false),
        ("rtmp://0.0.0.0:1936/app", true),
        ("rtmp://10.0.0.5:1936/app?listen=1", true),
        ("rtmp://10.0.0.5:1936/app", false),
        ("rtsp://10.0.0.5/live", false),
    ] {
        let s = parse(url);
        assert_eq!(s.is_listener(), listens, "{url}");
        let recent = s.recent_url();
        assert_eq!(parse(&recent), s, "{url} came back from {recent}");
    }
}

#[test]
fn recent_urls_keep_every_choice_of_the_panel() {
    for (url, recent) in [
        (
            "srt://h:9000?streamid=%23!::r=live/cam1&latency=250",
            "srt://h:9000?latency=250&streamid=%23!::r=live/cam1",
        ),
        // `&` and `%` in a value would split or change the query if they were not escaped.
        (
            "srt://h:9000?streamid=a%26b%25c",
            "srt://h:9000?streamid=a%26b%25c",
        ),
        (
            "rtsp://user:pw@h/live?rtsp_transport=udp",
            "rtsp://user@h:554/live?rtsp_transport=udp",
        ),
        ("rtsp://h/live", "rtsp://h:554/live"),
        ("rtsp://[fe80::1]:8554/live", "rtsp://[fe80::1]:8554/live"),
    ] {
        assert_eq!(parse(url).recent_url(), recent, "{url}");
        assert_eq!(parse(recent).recent_url(), recent, "{recent}");
    }
}

#[test]
fn the_remote_address_is_host_and_port() {
    assert_eq!(parse("srt://10.0.0.5:9000").address(), "10.0.0.5:9000");
    assert_eq!(parse("rtsp://[fe80::1]/live").address(), "[fe80::1]:554");
}

/// The operator types the URL, so a cut-off escape is ordinary input.
#[test]
fn a_cut_off_percent_escape_is_kept_as_typed() {
    for (typed, id) in [
        ("100%", "100%"),
        ("a%4", "a%4"),
        ("%zz", "%zz"),
        ("%41%", "A%"),
        ("%5a", "Z"),
    ] {
        let s = parse(&format!("srt://h:9000?streamid={typed}"));
        assert_eq!(s.srt_stream_id.as_deref(), Some(id), "{typed}");
    }
}

#[test]
fn choices_given_in_full_read_as_the_defaults() {
    let same = [
        ("rtsp://h/live?rtsp_transport=tcp", "rtsp://h/live"),
        ("rtmp://h/app?listen=0", "rtmp://h/app"),
        ("srt://h:9000?mode=caller&latency=120", "srt://h:9000"),
        // libsrt reads the key length from the sender, so the key is dropped.
        ("srt://h:9000?pbkeylen=16", "srt://h:9000"),
    ];
    for (full, short) in same {
        assert_eq!(parse(full), parse(short), "{full}");
    }
    // Nobody can call the address that means "every interface".
    for url in ["srt://:9000?mode=caller", "srt://0.0.0.0:9000?mode=caller"] {
        assert_eq!(
            StreamSpec::parse(url),
            Err(StreamError::BadValue { key: "mode".into() }),
            "{url}"
        );
    }
}

/// libsrt reads the length of the UTF-8 text, not the number of its characters.
#[test]
fn passphrase_limit_counts_bytes() {
    assert!(Passphrase::new("e".repeat(79)).is_some());
    assert!(Passphrase::new("\u{e9}".repeat(39)).is_some());
    assert!(Passphrase::new("\u{e9}".repeat(40)).is_none());
    assert!(Passphrase::new("\u{e9}".repeat(5)).is_some());
}

#[test]
fn srt_url_with_the_ipv6_wildcard_listens() {
    let s = parse("srt://[::]:9000");
    assert_eq!(s.srt_mode, SrtMode::Listener);
    assert_eq!((s.host.as_str(), s.port), ("::", 9000));
    assert_eq!(s.display_url(), "srt://[::]:9000");
    assert_eq!(parse(&s.display_url()), s);
    assert!(StreamSpec::parse("srt://[::]:9000?mode=caller").is_err());
    assert_eq!(parse("srt://[::1]:9000").srt_mode, SrtMode::Caller);
}
