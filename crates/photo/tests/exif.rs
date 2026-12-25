use anyplay_photo::exif::{self, ExifError};

/// A TIFF block with IFD0 (Make, Model, DateTime, Exif pointer) and an Exif IFD.
struct Builder {
    be: bool,
}

enum Val<'a> {
    Ascii(&'a str),
    Short(u16),
    Rational(u32, u32),
    Long(u32),
}

impl Builder {
    fn u16(&self, v: u16) -> [u8; 2] {
        if self.be {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }
    fn u32(&self, v: u32) -> [u8; 4] {
        if self.be {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    /// Writes one IFD at `at` (its offset in the block); returns its bytes and the extra data.
    fn ifd(&self, at: u32, entries: &[(u16, Val)]) -> Vec<u8> {
        let mut head = Vec::new();
        let mut data = Vec::new();
        let data_at = at + 2 + 12 * entries.len() as u32 + 4;
        head.extend_from_slice(&self.u16(entries.len() as u16));
        for (tag, v) in entries {
            head.extend_from_slice(&self.u16(*tag));
            let (ty, count, bytes): (u16, u32, Vec<u8>) = match v {
                Val::Ascii(s) => {
                    let mut b = s.as_bytes().to_vec();
                    b.push(0);
                    (2, b.len() as u32, b)
                }
                Val::Short(n) => (3, 1, self.u16(*n).to_vec()),
                Val::Long(n) => (4, 1, self.u32(*n).to_vec()),
                Val::Rational(a, b) => (5, 1, [self.u32(*a), self.u32(*b)].concat()),
            };
            head.extend_from_slice(&self.u16(ty));
            head.extend_from_slice(&self.u32(count));
            if bytes.len() <= 4 {
                let mut b = bytes.clone();
                b.resize(4, 0);
                head.extend_from_slice(&b);
            } else {
                head.extend_from_slice(&self.u32(data_at + data.len() as u32));
                data.extend_from_slice(&bytes);
                if data.len() % 2 == 1 {
                    data.push(0);
                }
            }
        }
        head.extend_from_slice(&self.u32(0));
        head.extend_from_slice(&data);
        head
    }

    fn block(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(if self.be { b"MM" } else { b"II" });
        out.extend_from_slice(&self.u16(42));
        out.extend_from_slice(&self.u32(8));
        // IFD0 first with a placeholder Exif pointer, then the Exif IFD after it.
        let ifd0 = |exif_at: u32| {
            self.ifd(
                8,
                &[
                    (0x010f, Val::Ascii("Canon")),
                    (0x0110, Val::Ascii("Canon EOS R5")),
                    (0x0132, Val::Ascii("2026:01:02 03:04:05")),
                    (0x8769, Val::Long(exif_at)),
                ],
            )
        };
        let exif_at = 8 + ifd0(0).len() as u32;
        out.extend_from_slice(&ifd0(exif_at));
        out.extend_from_slice(&self.ifd(
            exif_at,
            &[
                (0x829a, Val::Rational(1, 250)),
                (0x829d, Val::Rational(28, 10)),
                (0x8827, Val::Short(400)),
                (0x9003, Val::Ascii("2026:12:16 10:30:05")),
                (0x920a, Val::Rational(50, 1)),
                (0xa434, Val::Ascii("RF50mm F1.2 L USM")),
            ],
        ));
        out
    }
}

#[test]
fn exif_reader_reads_make_model_and_exposure() {
    let e = exif::parse(&Builder { be: false }.block()).unwrap();
    assert_eq!(e.make.as_deref(), Some("Canon"));
    assert_eq!(e.model.as_deref(), Some("Canon EOS R5"));
    assert_eq!(e.lens.as_deref(), Some("RF50mm F1.2 L USM"));
    assert_eq!(e.iso, Some(400));
    assert_eq!(e.exposure_s, Some(1.0 / 250.0));
    assert_eq!(e.f_number, Some(2.8));
    assert_eq!(e.focal_mm, Some(50.0));
    // The original capture time wins over the file's DateTime.
    assert_eq!(e.capture_time.as_deref(), Some("2026:12:16 10:30:05"));
    // HEIF stores the block after a 4-byte offset to the TIFF header.
    let mut heif = vec![0, 0, 0, 6];
    heif.extend_from_slice(b"Exif\0\0");
    heif.extend_from_slice(&Builder { be: false }.block());
    assert_eq!(exif::parse_heif_block(&heif).unwrap(), e);
}

#[test]
fn exif_reader_reads_big_and_little_endian() {
    let le = exif::parse(&Builder { be: false }.block()).unwrap();
    let be = exif::parse(&Builder { be: true }.block()).unwrap();
    assert_eq!(le, be);
    assert_eq!(be.iso, Some(400));
    assert_eq!(be.model.as_deref(), Some("Canon EOS R5"));
}

#[test]
fn exif_reader_refuses_a_truncated_block() {
    let full = Builder { be: true }.block();
    assert_eq!(exif::parse(&full[..6]), Err(ExifError::Truncated));
    // Cut inside the Exif IFD: an offset now points past the end.
    for cut in [20, full.len() / 2, full.len() - 3] {
        assert_eq!(
            exif::parse(&full[..cut]),
            Err(ExifError::Truncated),
            "cut at {cut}"
        );
    }
    assert_eq!(exif::parse(b"XX*\0\0\0\0\x08"), Err(ExifError::NotTiff));
    assert_eq!(
        exif::parse_heif_block(&[0, 0, 0]),
        Err(ExifError::Truncated)
    );
    assert_eq!(
        exif::parse_heif_block(&[0, 0, 0, 200, 1, 2]),
        Err(ExifError::Truncated)
    );
}

#[test]
fn exposure_values_of_zero_are_no_facts() {
    // A lens without contacts writes 0/1 for the aperture and the focal length.
    let mut b = Builder { be: false }.block();
    let mut zero = |from: [u32; 2]| {
        let find = [from[0].to_le_bytes(), from[1].to_le_bytes()].concat();
        let at = b.windows(8).position(|w| w == find).unwrap();
        b[at..at + 8].copy_from_slice(&[0, 0, 0, 0, 1, 0, 0, 0]);
    };
    zero([1, 250]);
    zero([28, 10]);
    zero([50, 1]);
    let e = exif::parse(&b).unwrap();
    assert_eq!((e.exposure_s, e.f_number, e.focal_mm), (None, None, None));
}

#[test]
fn exif_without_the_original_time_uses_date_time() {
    let b = Builder { be: false };
    let mut block = b"II*\0\x08\0\0\0".to_vec();
    block.extend(b.ifd(8, &[(0x0132, Val::Ascii("2026:01:02 03:04:05"))]));
    let e = exif::parse(&block).unwrap();
    assert_eq!(e.capture_time.as_deref(), Some("2026:01:02 03:04:05"));
}

#[test]
fn exif_rational_over_zero_is_no_value() {
    let b = Builder { be: false };
    // IFD0 has one entry, the pointer to the Exif IFD at 26.
    let mut block = b"II*\0\x08\0\0\0".to_vec();
    block.extend(b.ifd(8, &[(0x8769, Val::Long(26))]));
    assert_eq!(block.len(), 26);
    block.extend(b.ifd(26, &[(0x829d, Val::Rational(28, 0))]));
    assert_eq!(exif::parse(&block).unwrap().f_number, None);
}
