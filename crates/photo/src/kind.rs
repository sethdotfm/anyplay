//! What kind of photo a file is, from its extension and its first bytes.

/// A camera RAW format that LibRaw reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawFormat {
    /// Lowercase, without the dot.
    pub extension: &'static str,
    /// The CODEC fact, such as "CANON CR2".
    pub name: &'static str,
    magic: Magic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Magic {
    /// `II*\0` or `MM\0*`.
    Tiff,
    /// A TIFF header with a maker's own version word, or the TIFF one.
    Olympus,
    Panasonic,
    Fuji,
    CanonCrw,
    /// ISO base media with the `crx ` brand.
    CanonCr3,
    Sigma,
    Minolta,
    /// Phase One and Leaf: TIFF, or their own `IIII` header.
    PhaseOne,
}

const fn raw(extension: &'static str, name: &'static str, magic: Magic) -> RawFormat {
    RawFormat {
        extension,
        name,
        magic,
    }
}

/// The RAW formats that open. LibRaw reads more cameras than this list, but these are the
/// extensions that the cameras write.
pub const RAW_FORMATS: &[RawFormat] = &[
    raw("cr2", "CANON CR2", Magic::Tiff),
    raw("cr3", "CANON CR3", Magic::CanonCr3),
    raw("crw", "CANON CRW", Magic::CanonCrw),
    raw("nef", "NIKON NEF", Magic::Tiff),
    raw("nrw", "NIKON NRW", Magic::Tiff),
    raw("arw", "SONY ARW", Magic::Tiff),
    raw("srf", "SONY SRF", Magic::Tiff),
    raw("sr2", "SONY SR2", Magic::Tiff),
    raw("raf", "FUJIFILM RAF", Magic::Fuji),
    raw("orf", "OLYMPUS ORF", Magic::Olympus),
    raw("rw2", "PANASONIC RW2", Magic::Panasonic),
    raw("rwl", "LEICA RWL", Magic::Panasonic),
    raw("dng", "DNG", Magic::Tiff),
    raw("pef", "PENTAX PEF", Magic::Tiff),
    raw("srw", "SAMSUNG SRW", Magic::Tiff),
    raw("3fr", "HASSELBLAD 3FR", Magic::Tiff),
    raw("fff", "HASSELBLAD FFF", Magic::Tiff),
    raw("iiq", "PHASE ONE IIQ", Magic::PhaseOne),
    raw("mos", "LEAF MOS", Magic::PhaseOne),
    raw("mef", "MAMIYA MEF", Magic::Tiff),
    raw("mrw", "MINOLTA MRW", Magic::Minolta),
    raw("erf", "EPSON ERF", Magic::Tiff),
    raw("kdc", "KODAK KDC", Magic::Tiff),
    raw("dcr", "KODAK DCR", Magic::Tiff),
    raw("x3f", "SIGMA X3F", Magic::Sigma),
    raw("gpr", "GOPRO GPR", Magic::Tiff),
];

/// HEIF and AVIF extensions. The brand in the file decides which of the two a file is.
const HEIF_EXTENSIONS: &[&str] = &["heic", "heif", "hif", "avif"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotoKind {
    Raw(RawFormat),
    /// HEIC or HEIF: HEVC pictures in an ISO base media file.
    Heif,
    Avif,
}

impl PhotoKind {
    /// The CODEC fact.
    pub fn name(&self) -> &'static str {
        match self {
            PhotoKind::Raw(f) => f.name,
            PhotoKind::Heif => "HEIC",
            PhotoKind::Avif => "AVIF",
        }
    }

    pub fn is_raw(&self) -> bool {
        matches!(self, PhotoKind::Raw(_))
    }
}

/// Every extension that opens as a photo, for the OPEN FILE dialog.
pub fn extensions() -> Vec<&'static str> {
    RAW_FORMATS
        .iter()
        .map(|f| f.extension)
        .chain(HEIF_EXTENSIONS.iter().copied())
        .collect()
}

/// How many bytes `kind_of` reads.
pub const MAGIC_LEN: usize = 64;

fn is_tiff(head: &[u8]) -> bool {
    head.starts_with(b"II*\0") || head.starts_with(b"MM\0*")
}

/// The major and compatible brands of an ISO base media file, or `None` for another file.
fn brands(head: &[u8]) -> Option<Vec<[u8; 4]>> {
    if head.len() < 16 || &head[4..8] != b"ftyp" {
        return None;
    }
    let size = u32::from_be_bytes(head[..4].try_into().ok()?) as usize;
    let end = size.clamp(16, head.len());
    let mut out = vec![head[8..12].try_into().ok()?];
    // Bytes 12..16 are the minor version.
    out.extend(head[16..end].as_chunks::<4>().0.iter().copied());
    Some(out)
}

fn bmff_kind(head: &[u8]) -> Option<PhotoKind> {
    let b = brands(head)?;
    let major = b[0];
    if &major == b"crx " {
        return RAW_FORMATS
            .iter()
            .find(|f| f.extension == "cr3")
            .map(|f| PhotoKind::Raw(*f));
    }
    let has = |x: &[u8; 4]| b.iter().any(|v| v == x);
    if &major == b"avif" || &major == b"avis" {
        return Some(PhotoKind::Avif);
    }
    const HEIF: [&[u8; 4]; 6] = [b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx"];
    if HEIF.contains(&&major) {
        return Some(PhotoKind::Heif);
    }
    if &major == b"mif1" || &major == b"msf1" {
        if has(b"avif") {
            return Some(PhotoKind::Avif);
        }
        return Some(PhotoKind::Heif);
    }
    None
}

fn magic_matches(m: Magic, head: &[u8]) -> bool {
    match m {
        Magic::Tiff => is_tiff(head),
        Magic::Olympus => {
            is_tiff(head)
                || head.starts_with(b"IIRO")
                || head.starts_with(b"IIRS")
                || head.starts_with(b"MMOR")
        }
        Magic::Panasonic => is_tiff(head) || head.starts_with(b"IIU\0"),
        Magic::Fuji => head.starts_with(b"FUJIFILM"),
        Magic::CanonCrw => {
            head.len() >= 14 && head.starts_with(b"II") && &head[6..14] == b"HEAPCCDR"
        }
        Magic::CanonCr3 => false,
        Magic::Sigma => head.starts_with(b"FOVb"),
        Magic::Minolta => head.starts_with(b"\0MRM"),
        Magic::PhaseOne => is_tiff(head) || head.starts_with(b"IIII"),
    }
}

/// The kind of a file with extension `ext` whose first bytes are `head`. An ISO base media file
/// is decided by its brand; any other file needs a RAW extension and that format's magic.
pub fn kind_of(ext: &str, head: &[u8]) -> Option<PhotoKind> {
    let ext = ext.to_ascii_lowercase();
    if brands(head).is_some() {
        let k = bmff_kind(head)?;
        // A movie or a CR3 needs a photo extension too, so that a renamed .mp4 is not a photo.
        let ok = match k {
            PhotoKind::Raw(f) => f.extension == ext,
            PhotoKind::Heif | PhotoKind::Avif => HEIF_EXTENSIONS.contains(&ext.as_str()),
        };
        return ok.then_some(k);
    }
    let f = RAW_FORMATS.iter().find(|f| f.extension == ext)?;
    magic_matches(f.magic, head).then_some(PhotoKind::Raw(*f))
}

/// Reads the first bytes of `path`. `Ok(None)` for a file that is no photo.
pub fn kind(path: &std::path::Path) -> std::io::Result<Option<PhotoKind>> {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return Ok(None);
    };
    let ext = ext.to_ascii_lowercase();
    if !extensions().contains(&ext.as_str()) {
        return Ok(None);
    }
    use std::io::Read;
    let mut head = Vec::with_capacity(MAGIC_LEN);
    std::fs::File::open(path)?
        .take(MAGIC_LEN as u64)
        .read_to_end(&mut head)?;
    Ok(kind_of(&ext, &head))
}
