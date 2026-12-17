use anyplay_probe::{Container, Tags};

fn iso(brand: Option<&str>) -> Container {
    Container {
        format_name: Some("mov,mp4,m4a,3gp,3g2,mj2".into()),
        format_long_name: Some("QuickTime / MOV".into()),
        duration_secs: None,
        start_time_secs: None,
        size_bytes: None,
        bit_rate: None,
        tags: Tags(
            brand
                .map(|b| vec![("major_brand".to_owned(), b.to_owned())])
                .unwrap_or_default(),
        ),
        fields: Vec::new(),
    }
}

#[test]
fn brand_decides_for_the_iso_family() {
    // The reported case: an MP4 that ffprobe long-names "QuickTime / MOV".
    assert_eq!(iso(Some("isom")).display_name(Some("mp4")).unwrap(), "MP4");
    assert_eq!(iso(Some("mp42")).display_name(Some("mp4")).unwrap(), "MP4");
    assert_eq!(
        iso(Some("qt  ")).display_name(Some("mov")).unwrap(),
        "QuickTime / MOV"
    );
    assert_eq!(iso(Some("3gp4")).display_name(None).unwrap(), "3GP");
    assert_eq!(iso(Some("3g2a")).display_name(None).unwrap(), "3GPP2");
    assert_eq!(iso(Some("M4A ")).display_name(Some("m4a")).unwrap(), "M4A");
}

#[test]
fn brand_wins_over_the_extension() {
    // An MP4 renamed to .mov is still an MP4, and a MOV renamed to .mp4 is still a MOV.
    assert_eq!(iso(Some("isom")).display_name(Some("mov")).unwrap(), "MP4");
    assert_eq!(
        iso(Some("qt  ")).display_name(Some("MP4")).unwrap(),
        "QuickTime / MOV"
    );
}

#[test]
fn extension_decides_without_a_known_brand() {
    assert_eq!(
        iso(None).display_name(Some("mov")).unwrap(),
        "QuickTime / MOV"
    );
    assert_eq!(iso(None).display_name(Some("MP4")).unwrap(), "MP4");
    assert_eq!(iso(Some("zzzz")).display_name(Some("mp4")).unwrap(), "MP4");
    // Nothing to go on: the format's own long name.
    assert_eq!(iso(None).display_name(None).unwrap(), "QuickTime / MOV");
}

#[test]
fn other_containers_keep_their_name() {
    let mxf = Container {
        format_name: Some("mxf".into()),
        format_long_name: Some("MXF (Material eXchange Format)".into()),
        ..iso(None)
    };
    assert_eq!(
        mxf.display_name(Some("mov")).unwrap(),
        "MXF (Material eXchange Format)"
    );
    let bare = Container {
        format_name: Some("avi".into()),
        format_long_name: None,
        ..iso(None)
    };
    assert_eq!(bare.display_name(None).unwrap(), "AVI");
}
