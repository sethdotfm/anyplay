use crate::theme::Face;
use egui::epaint::text::VariationCoords;
use egui::{Context, FontData, FontDefinitions, FontFamily, FontTweak};

pub const NEXT_TTF: &[u8] = include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-VF.ttf");
const MONO_TTF: &[u8] = include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleMono-VF.ttf");
/// Last fallback of every family, so that file text shows no missing-glyph box. Basic plane only.
/// Also written out for mpv, which draws the captions with it.
pub const FALLBACK_OTF: &[u8] = include_bytes!("../../../assets/fonts/Unifont.otf");
const FALLBACK: &str = "Unifont";

pub const REGULAR: u16 = 400;
pub const SEMIBOLD: u16 = 600;

const NEXT_REGULAR: &str = "Atkinson Hyperlegible Next";
const NEXT_SEMIBOLD: &str = "Atkinson Hyperlegible Next SemiBold";
const MONO_REGULAR: &str = "Atkinson Hyperlegible Mono";
const MONO_SEMIBOLD: &str = "Atkinson Hyperlegible Mono SemiBold";

/// Regular is the proportional and monospace family. Weights from 600 up map to a named family,
/// because `FontId` has no weight.
pub fn family(face: Face, weight: u16) -> FontFamily {
    match (face, weight >= SEMIBOLD) {
        (Face::Next, false) => FontFamily::Proportional,
        (Face::Mono, false) => FontFamily::Monospace,
        (Face::Next, true) => FontFamily::Name(NEXT_SEMIBOLD.into()),
        (Face::Mono, true) => FontFamily::Name(MONO_SEMIBOLD.into()),
        (Face::Unifont, _) => face.family(),
    }
}

/// Both weights are set explicitly so the result does not depend on the file's default instance.
fn variable(ttf: &'static [u8], weight: u16) -> FontData {
    FontData::from_static(ttf).tweak(FontTweak {
        coords: VariationCoords::new([(b"wght", f32::from(weight))]),
        ..FontTweak::default()
    })
}

fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::empty();
    let faces = [
        (NEXT_REGULAR, NEXT_TTF, REGULAR, FontFamily::Proportional),
        (
            NEXT_SEMIBOLD,
            NEXT_TTF,
            SEMIBOLD,
            family(Face::Next, SEMIBOLD),
        ),
        (MONO_REGULAR, MONO_TTF, REGULAR, FontFamily::Monospace),
        (
            MONO_SEMIBOLD,
            MONO_TTF,
            SEMIBOLD,
            family(Face::Mono, SEMIBOLD),
        ),
    ];
    defs.font_data.insert(
        FALLBACK.to_owned(),
        FontData::from_static(FALLBACK_OTF).into(),
    );
    for (name, ttf, weight, fam) in faces {
        defs.font_data
            .insert(name.to_owned(), variable(ttf, weight).into());
        defs.families
            .insert(fam, vec![name.to_owned(), FALLBACK.to_owned()]);
    }
    defs.families
        .insert(Face::Unifont.family(), vec![FALLBACK.to_owned()]);
    defs
}

/// Replaces egui's fonts. Takes effect at the start of the next pass.
pub fn install(ctx: &Context) {
    ctx.set_fonts(definitions());
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{FontId, RawInput};
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts")
    }

    fn ctx() -> Context {
        let ctx = Context::default();
        install(&ctx);
        // epaint panics when a pass output is dropped with texture uploads nobody applied.
        ctx.run_ui(RawInput::default(), |_| {})
            .textures_delta
            .clear();
        ctx
    }

    fn width(ctx: &Context, text: &str, family: FontFamily) -> f32 {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.into(), FontId::new(20.0, family), Default::default())
                .size()
                .x
        })
    }

    const ALL: [(Face, u16); 4] = [
        (Face::Next, REGULAR),
        (Face::Next, SEMIBOLD),
        (Face::Mono, REGULAR),
        (Face::Mono, SEMIBOLD),
    ];

    #[test]
    fn fonts_load() {
        let ctx = ctx();
        assert_eq!(family(Face::Next, REGULAR), FontFamily::Proportional);
        assert_eq!(family(Face::Mono, REGULAR), FontFamily::Monospace);
        for (face, weight) in ALL {
            let w = width(&ctx, "Timecode 01:02:03:04", family(face, weight));
            assert!(w > 50.0, "{face:?} {weight}: width {w}");
        }
        // Different faces give different widths for the same text.
        let next = width(&ctx, "Illinois WWW", FontFamily::Proportional);
        let mono = width(&ctx, "Illinois WWW", FontFamily::Monospace);
        assert!((next - mono).abs() > 1.0, "next {next} mono {mono}");
    }

    #[test]
    fn mono_is_monospaced() {
        let ctx = ctx();
        for weight in [REGULAR, SEMIBOLD] {
            let f = family(Face::Mono, weight);
            let narrow = width(&ctx, "iiiiiiii", f.clone());
            let wide = width(&ctx, "WWWWWWWW", f);
            assert!((narrow - wide).abs() < 0.01, "{weight}: {narrow} vs {wide}");
        }
    }

    #[test]
    fn fonts_weights_present() {
        for (name, ttf) in [("Next", NEXT_TTF), ("Mono", MONO_TTF)] {
            let axes = FontData::from_static(ttf).variation_axes();
            let wght = axes
                .iter()
                .find(|a| a.tag == egui::epaint::text::Tag::new(b"wght"))
                .unwrap_or_else(|| panic!("{name}: no wght axis"));
            for w in [REGULAR, SEMIBOLD] {
                assert!(
                    wght.range.contains(f32::from(w)),
                    "{name}: {w} outside {:?}",
                    wght.range
                );
            }
        }
        // The proportional face gets wider at 600, so the axis setting reaches the layout.
        let ctx = ctx();
        let text = "Loudness integrated";
        let regular = width(&ctx, text, family(Face::Next, REGULAR));
        let semi = width(&ctx, text, family(Face::Next, SEMIBOLD));
        assert!(semi > regular + 0.5, "regular {regular}, semibold {semi}");
        // Mono advances do not change with weight, so compare the drawn glyph shapes.
        let shape = |weight| {
            ctx.fonts_mut(|f| {
                let g = f.layout_no_wrap(
                    "0".into(),
                    FontId::new(40.0, family(Face::Mono, weight)),
                    Default::default(),
                );
                let m = &g.rows[0].visuals.mesh;
                let (min, max) = m.vertices.iter().fold((f32::MAX, f32::MIN), |a, v| {
                    (a.0.min(v.uv.x), a.1.max(v.uv.x))
                });
                (max - min, m.vertices.len())
            })
        };
        assert_ne!(
            shape(REGULAR).0,
            shape(SEMIBOLD).0,
            "mono weights look the same"
        );
    }

    #[test]
    fn fonts_have_required_glyphs() {
        let ctx = ctx();
        let required = "0123456789\
            abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ\
            \u{2212}\u{00d7}\u{00b7}~+-:.,;()%/";
        for (face, weight) in ALL {
            let id = FontId::new(14.0, family(face, weight));
            let missing: Vec<char> =
                ctx.fonts_mut(|f| required.chars().filter(|c| !f.has_glyph(&id, *c)).collect());
            assert!(missing.is_empty(), "{face:?} {weight}: missing {missing:?}");
        }
    }

    #[test]
    fn fonts_fall_back_for_caption_characters() {
        let ctx = ctx();
        for (face, weight) in ALL {
            let id = FontId::new(14.0, family(face, weight));
            let missing: Vec<char> = ctx.fonts_mut(|f| {
                "\u{266a}\u{266b}\u{2588}\u{2665}\u{2190}\u{250c}\u{3042}\u{97f3}\u{d55c}\u{0434}\u{03b1}\u{0627}\u{05d0}\u{0e01}"
                    .chars()
                    .filter(|c| !f.has_glyph(&id, *c))
                    .collect()
            });
            assert!(missing.is_empty(), "{face:?} {weight}: missing {missing:?}");
        }
    }

    fn sha256(path: &Path) -> String {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn fonts_license_present() {
        let dir = assets();
        for name in ["OFL.txt", "OFL-Mono.txt", "OFL-Unifont.txt"] {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            assert!(text.contains("SIL OPEN FONT LICENSE Version 1.1"), "{name}");
        }
        let readme = std::fs::read_to_string(dir.join("README.md")).unwrap();
        let mut checked = Vec::new();
        for line in readme.lines().filter(|l| l.starts_with('|')) {
            let cells: Vec<&str> = line
                .split('|')
                .map(|c| c.trim().trim_matches('`'))
                .collect();
            let hash = cells
                .iter()
                .find(|c| c.len() == 64 && c.chars().all(|ch| ch.is_ascii_hexdigit()));
            if let (Some(file), Some(hash)) = (cells.get(1), hash) {
                assert_eq!(sha256(&dir.join(file)), *hash, "{file}");
                checked.push(file.to_string());
            }
        }
        for want in [
            "AtkinsonHyperlegibleNext-VF.ttf",
            "AtkinsonHyperlegibleMono-VF.ttf",
            "OFL.txt",
            "OFL-Mono.txt",
            "Unifont.otf",
            "OFL-Unifont.txt",
        ] {
            assert!(
                checked.iter().any(|c| c == want),
                "README has no hash for {want}"
            );
        }
    }

    #[test]
    fn bundled_files_match_the_embedded_bytes() {
        let dir = assets();
        assert_eq!(
            std::fs::read(dir.join("AtkinsonHyperlegibleNext-VF.ttf")).unwrap(),
            NEXT_TTF
        );
        assert_eq!(
            std::fs::read(dir.join("AtkinsonHyperlegibleMono-VF.ttf")).unwrap(),
            MONO_TTF
        );
        assert_eq!(
            std::fs::read(dir.join("Unifont.otf")).unwrap(),
            FALLBACK_OTF
        );
    }

    #[test]
    fn fonts_size_budget() {
        let total: u64 = std::fs::read_dir(assets())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "ttf" || e == "otf"))
            .map(|p| std::fs::metadata(p).unwrap().len())
            .sum();
        assert!(total > 0 && total < 6_000_000, "fonts total {total} bytes");
    }

    #[test]
    fn weights_from_600_up_use_the_semibold_family() {
        assert_eq!(family(Face::Next, 500), FontFamily::Proportional);
        assert_eq!(family(Face::Next, 700), family(Face::Next, SEMIBOLD));
        assert_ne!(family(Face::Next, SEMIBOLD), family(Face::Mono, SEMIBOLD));
    }
}
