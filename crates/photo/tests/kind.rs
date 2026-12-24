use anyplay_photo::{PhotoKind, RAW_FORMATS, kind_of};

const TIFF_LE: &[u8] = b"II*\0\x08\0\0\0";
const TIFF_BE: &[u8] = b"MM\0*\0\0\0\x08";

fn bmff(brand: &[u8; 4], compatible: &[&[u8; 4]]) -> Vec<u8> {
    let mut v = Vec::new();
    let size = 16 + 4 * compatible.len() as u32;
    v.extend_from_slice(&size.to_be_bytes());
    v.extend_from_slice(b"ftyp");
    v.extend_from_slice(brand);
    v.extend_from_slice(&[0, 0, 0, 0]);
    for c in compatible {
        v.extend_from_slice(*c);
    }
    v
}

#[test]
fn photo_kind_reads_extension_and_magic() {
    // A TIFF-based RAW needs its extension and the TIFF magic.
    let dng = kind_of("dng", TIFF_LE).expect("dng");
    assert!(matches!(dng, PhotoKind::Raw(f) if f.extension == "dng"));
    assert!(matches!(kind_of("NEF", TIFF_BE), Some(PhotoKind::Raw(f)) if f.extension == "nef"));
    assert_eq!(
        kind_of("dng", b"\x89PNG\r\n\x1a\n"),
        None,
        "a PNG named .dng"
    );
    // A plain TIFF is a still of the image demuxer, not a photo.
    assert_eq!(kind_of("tif", TIFF_LE), None);
    // Formats with a magic of their own.
    assert!(
        matches!(kind_of("orf", b"IIRO\x08\0\0\0"), Some(PhotoKind::Raw(f)) if f.extension == "orf")
    );
    assert!(
        matches!(kind_of("rw2", b"IIU\0\x18\0\0\0"), Some(PhotoKind::Raw(f)) if f.extension == "rw2")
    );
    assert!(
        matches!(kind_of("raf", b"FUJIFILMCCD-RAW 0201"), Some(PhotoKind::Raw(f)) if f.extension == "raf")
    );
    // CR3, HEIC and AVIF are ISO base media files: the brand decides, not the extension.
    assert!(
        matches!(kind_of("cr3", &bmff(b"crx ", &[b"crx ", b"isom"])), Some(PhotoKind::Raw(f)) if f.extension == "cr3")
    );
    assert_eq!(
        kind_of("heic", &bmff(b"heic", &[b"mif1", b"heic"])),
        Some(PhotoKind::Heif)
    );
    assert_eq!(
        kind_of("HEIF", &bmff(b"mif1", &[b"mif1", b"heic"])),
        Some(PhotoKind::Heif)
    );
    assert_eq!(
        kind_of("avif", &bmff(b"avif", &[b"avif", b"mif1"])),
        Some(PhotoKind::Avif)
    );
    assert_eq!(
        kind_of("heic", &bmff(b"avif", &[b"avif", b"mif1"])),
        Some(PhotoKind::Avif),
        "AVIF named .heic"
    );
    assert_eq!(
        kind_of("mp4", &bmff(b"isom", &[b"isom", b"mp42"])),
        None,
        "a movie"
    );
    assert_eq!(
        kind_of("heic", &bmff(b"isom", &[b"isom"])),
        None,
        "a movie named .heic"
    );
    assert_eq!(kind_of("heic", b"\0\0"), None, "too short");
    assert_eq!(kind_of("mov", TIFF_LE), None);
}

#[test]
fn raw_extensions_cover_the_libraw_formats() {
    for ext in [
        "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "rwl", "dng",
        "pef", "srw", "3fr", "fff", "iiq", "mos", "mef", "mrw", "erf", "kdc", "dcr", "x3f",
    ] {
        assert!(
            RAW_FORMATS.iter().any(|f| f.extension == ext),
            "{ext} is missing"
        );
    }
    for f in RAW_FORMATS {
        assert_eq!(f.extension, f.extension.to_lowercase());
        assert!(
            !f.name.is_empty() && f.name == f.name.to_uppercase(),
            "{}",
            f.name
        );
    }
    let names: Vec<_> = RAW_FORMATS.iter().map(|f| f.name).collect();
    assert!(
        names.contains(&"CANON CR2") && names.contains(&"DNG"),
        "{names:?}"
    );
    // The dialog lists every RAW, HEIF and AVIF extension once.
    let all = anyplay_photo::extensions();
    for ext in ["cr3", "dng", "heic", "heif", "avif"] {
        assert_eq!(all.iter().filter(|e| **e == ext).count(), 1, "{ext}");
    }
}

#[test]
fn raw_formats_with_their_own_magic_need_it() {
    for (ext, head) in [
        ("crw", &b"II\x1a\0\0\0HEAPCCDR"[..]),
        ("x3f", b"FOVb\0\0\x02\0"),
        ("mrw", b"\0MRM\0\0\0\0"),
        ("iiq", b"IIII\0\0\0\0"),
    ] {
        let k = kind_of(ext, head);
        assert!(
            matches!(k, Some(PhotoKind::Raw(f)) if f.extension == ext),
            "{ext}: {k:?}"
        );
        assert_eq!(kind_of(ext, b"not a raw file"), None, "{ext}");
    }
}

#[test]
fn compatible_brand_decides_between_heif_and_avif() {
    let k = kind_of("avif", &bmff(b"mif1", &[b"mif1", b"avif"]));
    assert_eq!(k, Some(PhotoKind::Avif));
}
