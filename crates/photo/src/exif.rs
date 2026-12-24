//! A small EXIF reader for the camera facts: the TIFF block that HEIF and AVIF carry. LibRaw
//! reads the EXIF of a RAW itself. Every offset is checked: a block cut short is an error, never
//! a read past its end.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exif {
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub iso: Option<u32>,
    /// Seconds.
    pub exposure_s: Option<f64>,
    pub f_number: Option<f64>,
    pub focal_mm: Option<f64>,
    /// As the file writes it: "YYYY:MM:DD HH:MM:SS".
    pub capture_time: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExifError {
    /// The block ends before an offset or a value that it names.
    Truncated,
    /// No `II*\0` or `MM\0*` header.
    NotTiff,
}

impl std::fmt::Display for ExifError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ExifError::Truncated => "EXIF block is cut short",
            ExifError::NotTiff => "EXIF block has no TIFF header",
        })
    }
}

impl std::error::Error for ExifError {}

const MAKE: u16 = 0x010f;
const MODEL: u16 = 0x0110;
const DATE_TIME: u16 = 0x0132;
const EXIF_IFD: u16 = 0x8769;
const EXPOSURE_TIME: u16 = 0x829a;
const F_NUMBER: u16 = 0x829d;
const ISO: u16 = 0x8827;
const DATE_TIME_ORIGINAL: u16 = 0x9003;
const FOCAL_LENGTH: u16 = 0x920a;
const LENS_MODEL: u16 = 0xa434;

/// A guard against a loop of IFD pointers and against a huge count in a broken file.
const MAX_ENTRIES: usize = 512;

struct Reader<'a> {
    b: &'a [u8],
    be: bool,
}

impl Reader<'_> {
    fn bytes(&self, at: usize, n: usize) -> Result<&[u8], ExifError> {
        at.checked_add(n)
            .and_then(|end| self.b.get(at..end))
            .ok_or(ExifError::Truncated)
    }
    fn u16(&self, at: usize) -> Result<u16, ExifError> {
        let b: [u8; 2] = self.bytes(at, 2)?.try_into().unwrap();
        Ok(if self.be {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    }
    fn u32(&self, at: usize) -> Result<u32, ExifError> {
        let b: [u8; 4] = self.bytes(at, 4)?.try_into().unwrap();
        Ok(if self.be {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    }
}

/// One IFD entry: the tag, its type and count, and where its value sits.
struct Entry {
    tag: u16,
    ty: u16,
    count: u32,
    value_at: usize,
}

fn type_size(ty: u16) -> usize {
    match ty {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

fn entries(r: &Reader, at: usize) -> Result<Vec<Entry>, ExifError> {
    let n = r.u16(at)? as usize;
    if n > MAX_ENTRIES {
        return Err(ExifError::Truncated);
    }
    // The whole table and the next-IFD word must be there.
    r.bytes(at, 2 + 12 * n + 4)?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let e = at + 2 + 12 * i;
        let (tag, ty, count) = (r.u16(e)?, r.u16(e + 2)?, r.u32(e + 4)?);
        let size = type_size(ty).saturating_mul(count as usize);
        let value_at = if size <= 4 {
            e + 8
        } else {
            r.u32(e + 8)? as usize
        };
        out.push(Entry {
            tag,
            ty,
            count,
            value_at,
        });
    }
    Ok(out)
}

fn ascii(r: &Reader, e: &Entry) -> Result<Option<String>, ExifError> {
    if e.ty != 2 {
        return Ok(None);
    }
    let raw = r.bytes(e.value_at, e.count as usize)?;
    let text = String::from_utf8_lossy(raw.split(|c| *c == 0).next().unwrap_or(&[]))
        .trim()
        .to_owned();
    Ok((!text.is_empty()).then_some(text))
}

fn rational(r: &Reader, e: &Entry) -> Result<Option<f64>, ExifError> {
    if !matches!(e.ty, 5 | 10) || e.count == 0 {
        return Ok(None);
    }
    let (a, b) = (r.u32(e.value_at)?, r.u32(e.value_at + 4)?);
    let (a, b) = if e.ty == 10 {
        (a as i32 as f64, b as i32 as f64)
    } else {
        (a as f64, b as f64)
    };
    Ok((b != 0.0).then(|| a / b))
}

fn integer(r: &Reader, e: &Entry) -> Result<Option<u32>, ExifError> {
    Ok(match e.ty {
        3 if e.count > 0 => Some(r.u16(e.value_at)? as u32),
        4 if e.count > 0 => Some(r.u32(e.value_at)?),
        _ => None,
    })
}

/// Reads a TIFF-structured EXIF block, starting at its `II` or `MM`.
pub fn parse(b: &[u8]) -> Result<Exif, ExifError> {
    if b.len() < 8 {
        return Err(ExifError::Truncated);
    }
    let be = match &b[..4] {
        b"II*\0" => false,
        b"MM\0*" => true,
        _ => return Err(ExifError::NotTiff),
    };
    let r = Reader { b, be };
    let mut out = Exif::default();
    let mut date_time = None;
    let mut exif_at = None;
    for e in entries(&r, r.u32(4)? as usize)? {
        match e.tag {
            MAKE => out.make = ascii(&r, &e)?,
            MODEL => out.model = ascii(&r, &e)?,
            DATE_TIME => date_time = ascii(&r, &e)?,
            EXIF_IFD => exif_at = integer(&r, &e)?,
            _ => {}
        }
    }
    if let Some(at) = exif_at {
        for e in entries(&r, at as usize)? {
            match e.tag {
                EXPOSURE_TIME => out.exposure_s = rational(&r, &e)?.filter(|v| *v > 0.0),
                F_NUMBER => out.f_number = rational(&r, &e)?.filter(|v| *v > 0.0),
                ISO => out.iso = integer(&r, &e)?,
                DATE_TIME_ORIGINAL => out.capture_time = ascii(&r, &e)?,
                FOCAL_LENGTH => out.focal_mm = rational(&r, &e)?.filter(|v| *v > 0.0),
                LENS_MODEL => out.lens = ascii(&r, &e)?,
                _ => {}
            }
        }
    }
    if out.capture_time.is_none() {
        out.capture_time = date_time;
    }
    Ok(out)
}

/// Reads the EXIF item of a HEIF file: a 4-byte big-endian offset to the TIFF header, then the
/// block (often after "Exif\0\0").
pub fn parse_heif_block(b: &[u8]) -> Result<Exif, ExifError> {
    let skip: [u8; 4] = b.get(..4).ok_or(ExifError::Truncated)?.try_into().unwrap();
    let start = 4usize
        .checked_add(u32::from_be_bytes(skip) as usize)
        .ok_or(ExifError::Truncated)?;
    parse(b.get(start..).ok_or(ExifError::Truncated)?)
}
