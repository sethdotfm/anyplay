use anyplay_photo::{Backends, PhotoError, PhotoKind};

#[test]
fn photo_without_libraw_says_not_available() {
    let dir = std::env::temp_dir().join(format!("anyplay-photo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dng = dir.join("x.dng");
    std::fs::write(&dng, b"II*\0\x08\0\0\0\0\0\0\0").unwrap();
    let heic = dir.join("x.heic");
    std::fs::write(&heic, b"\0\0\0\x10ftypheic\0\0\0\0").unwrap();
    for (path, name) in [(&dng, "DNG"), (&heic, "HEIC")] {
        for err in [
            anyplay_photo::header_with(Backends::NONE, path).unwrap_err(),
            anyplay_photo::develop_with(Backends::NONE, path).unwrap_err(),
        ] {
            assert!(matches!(err, PhotoError::NotAvailable(_)), "{err:?}");
            let text = err.to_string();
            assert!(
                text.contains(name) && text.contains("not available"),
                "{text}"
            );
        }
    }
    // A file that is no photo is not one, with or without the libraries.
    let txt = dir.join("x.txt");
    std::fs::write(&txt, b"hello").unwrap();
    assert!(matches!(
        anyplay_photo::header_with(Backends::NONE, &txt),
        Err(PhotoError::NotAPhoto)
    ));
    assert!(matches!(
        anyplay_photo::kind(&dng).unwrap(),
        Some(PhotoKind::Raw(_))
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}
