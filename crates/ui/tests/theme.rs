use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod common;

use anyplay_ui::theme;
use egui::Color32;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Flatten the DESIGN.md front matter into `a.b.c -> raw value`. Handles only the 2-space
/// nested `key: value` subset the file uses.
fn front_matter() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(repo_root().join("DESIGN.md")).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("---"),
        "DESIGN.md must start with front matter"
    );
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut map = BTreeMap::new();
    for line in lines {
        if line == "---" {
            return map;
        }
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let (key, value) = line
            .trim()
            .split_once(':')
            .expect("front matter line without colon");
        let value = value.trim().trim_matches('"').to_string();
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let path: Vec<&str> = stack.iter().map(|(_, k)| k.as_str()).chain([key]).collect();
        let path = path.join(".");
        if value.is_empty() {
            stack.push((indent, key.to_string()));
        } else {
            map.insert(path, value);
        }
    }
    panic!("front matter has no closing ---");
}

fn group<'a>(fm: &'a BTreeMap<String, String>, prefix: &str) -> BTreeMap<String, &'a String> {
    let p = format!("{prefix}.");
    fm.iter()
        .filter_map(|(k, v)| k.strip_prefix(&p).map(|rest| (rest.to_string(), v)))
        .collect()
}

fn names_of<T>(table: &[(&str, T)]) -> Vec<String> {
    let mut names: Vec<String> = table.iter().map(|(n, _)| n.to_string()).collect();
    names.sort();
    names
}

fn parse_hex(s: &str) -> Color32 {
    let h = s
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("not a hex color: {s}"));
    let n = u32::from_str_radix(h, 16).unwrap();
    match h.len() {
        6 => Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8),
        // #rrggbbaa is straight alpha, as in CSS.
        8 => Color32::from_rgba_unmultiplied(
            (n >> 24) as u8,
            (n >> 16) as u8,
            (n >> 8) as u8,
            n as u8,
        ),
        _ => panic!("bad hex length: {s}"),
    }
}

fn px(s: &str) -> f32 {
    s.strip_suffix("px")
        .unwrap_or_else(|| panic!("not px: {s}"))
        .parse()
        .unwrap()
}

fn em(s: &str) -> f32 {
    s.strip_suffix("em")
        .unwrap_or_else(|| panic!("not em: {s}"))
        .parse()
        .unwrap()
}

/// "0 16px" is (0, 16); "8px" is (8, 8).
fn padding(s: &str) -> (f32, f32) {
    let parts: Vec<f32> = s
        .split_whitespace()
        .map(|p| p.strip_suffix("px").unwrap_or(p).parse().unwrap())
        .collect();
    match parts.as_slice() {
        [all] => (*all, *all),
        [v, h] => (*v, *h),
        other => panic!("unsupported padding {other:?}"),
    }
}

fn resolve_color(fm: &BTreeMap<String, String>, s: &str) -> Color32 {
    let name = s
        .strip_prefix("{colors.")
        .and_then(|r| r.strip_suffix('}'))
        .unwrap_or_else(|| panic!("bad color ref {s}"));
    parse_hex(
        fm.get(&format!("colors.{name}"))
            .unwrap_or_else(|| panic!("unknown color {name}")),
    )
}

fn resolve_radius(fm: &BTreeMap<String, String>, s: &str) -> f32 {
    let name = s
        .strip_prefix("{rounded.")
        .and_then(|r| r.strip_suffix('}'))
        .unwrap_or_else(|| panic!("bad radius ref {s}"));
    px(fm.get(&format!("rounded.{name}")).unwrap())
}

fn resolve_typography(s: &str) -> &str {
    s.strip_prefix("{typography.")
        .and_then(|r| r.strip_suffix('}'))
        .unwrap_or_else(|| panic!("bad typography ref {s}"))
}

#[test]
fn theme_matches_design_md_for_dark() {
    let fm = front_matter();

    let colors = group(&fm, "colors");
    assert_eq!(
        colors.keys().cloned().collect::<Vec<_>>(),
        names_of(theme::COLORS),
        "color token sets differ"
    );
    for (name, value) in theme::COLORS {
        assert_eq!(*value, parse_hex(colors[*name]), "color {name}");
    }

    let radii = group(&fm, "rounded");
    assert_eq!(
        radii.keys().cloned().collect::<Vec<_>>(),
        names_of(theme::RADII),
        "radius token sets differ"
    );
    for (name, value) in theme::RADII {
        assert_eq!(*value, px(radii[*name]), "radius {name}");
    }

    let spacing = group(&fm, "spacing");
    assert_eq!(
        spacing.keys().cloned().collect::<Vec<_>>(),
        names_of(theme::SPACING),
        "spacing token sets differ"
    );
    for (name, value) in theme::SPACING {
        assert_eq!(*value, px(spacing[*name]), "spacing {name}");
    }

    let sizes = group(&fm, "sizes");
    assert_eq!(
        sizes.keys().cloned().collect::<Vec<_>>(),
        names_of(theme::SIZES),
        "size token sets differ"
    );
    for (name, value) in theme::SIZES {
        assert_eq!(*value, px(sizes[*name]), "size {name}");
    }

    let typo = group(&fm, "typography");
    let mut typo_names: Vec<String> = typo
        .keys()
        .filter_map(|k| k.split('.').next())
        .map(String::from)
        .collect();
    typo_names.sort();
    typo_names.dedup();
    assert_eq!(
        typo_names,
        names_of(theme::TYPOGRAPHY),
        "typography token sets differ"
    );
    for (name, t) in theme::TYPOGRAPHY {
        let get = |field: &str| typo.get(&format!("{name}.{field}")).map(|s| s.as_str());
        assert_eq!(Some(t.face.name()), get("fontFamily"), "{name} font family");
        assert_eq!(t.size, px(get("fontSize").unwrap()), "{name} size");
        assert_eq!(
            t.weight,
            get("fontWeight").unwrap().parse::<u16>().unwrap(),
            "{name} weight"
        );
        assert_eq!(
            t.letter_spacing,
            get("letterSpacing").map_or(0.0, em),
            "{name} letter spacing"
        );
        assert_eq!(
            t.line_height,
            get("lineHeight").map(|s| s.parse::<f32>().unwrap()),
            "{name} line height"
        );
        let known = [
            "fontFamily",
            "fontSize",
            "fontWeight",
            "letterSpacing",
            "lineHeight",
        ];
        for key in typo
            .keys()
            .filter_map(|k| k.strip_prefix(&format!("{name}.")))
        {
            assert!(
                known.contains(&key),
                "typography {name} has unmodelled field {key}"
            );
        }
    }

    let comps = group(&fm, "components");
    let mut comp_names: Vec<String> = comps
        .keys()
        .filter_map(|k| k.split('.').next())
        .map(String::from)
        .collect();
    comp_names.sort();
    comp_names.dedup();
    assert_eq!(
        comp_names,
        names_of(theme::COMPONENTS),
        "component sets differ"
    );
    for (name, c) in theme::COMPONENTS {
        let get = |field: &str| comps.get(&format!("{name}.{field}")).map(|s| s.as_str());
        assert_eq!(
            c.background,
            get("backgroundColor").map(|s| resolve_color(&fm, s)),
            "{name} background"
        );
        assert_eq!(
            c.text,
            get("textColor").map(|s| resolve_color(&fm, s)),
            "{name} text color"
        );
        assert_eq!(
            c.typography,
            get("typography").map(resolve_typography),
            "{name} typography"
        );
        assert_eq!(
            c.rounded,
            get("rounded").map(|s| resolve_radius(&fm, s)),
            "{name} radius"
        );
        assert_eq!(c.height, get("height").map(px), "{name} height");
        assert_eq!(c.width, get("width").map(px), "{name} width");
        assert_eq!(c.padding, get("padding").map(padding), "{name} padding");
        assert_eq!(c.max_width, get("maxWidth").map(px), "{name} max width");
        assert_eq!(c.margin, get("margin").map(px), "{name} margin");
        let known = [
            "backgroundColor",
            "textColor",
            "typography",
            "rounded",
            "height",
            "width",
            "padding",
            "maxWidth",
            "margin",
        ];
        for key in comps
            .keys()
            .filter_map(|k| k.strip_prefix(&format!("{name}.")))
        {
            assert!(
                known.contains(&key),
                "component {name} has unmodelled field {key}"
            );
        }
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// A `#rrggbb` or `#rgb` literal: '#' then 3 or 6 hex digits that do not continue into more.
fn has_hex_literal(line: &str) -> bool {
    let b = line.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if c != b'#' {
            continue;
        }
        let digits = b[i + 1..]
            .iter()
            .take_while(|d| d.is_ascii_hexdigit())
            .count();
        if digits == 3 || digits == 6 {
            return true;
        }
    }
    false
}

#[test]
fn theme_no_color_outside_tokens() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let tokens = src.join("theme.rs");
    assert!(files.contains(&tokens) && files.contains(&src.join("panels").join("meters.rs")));
    // The app draws nothing of its own, so it has no colors either.
    let ui_files = files.len();
    rust_files(&src.join("../../app/src"), &mut files);
    assert!(files.len() > ui_files, "no app source");
    let mut hits = Vec::new();
    for file in files.iter().filter(|f| **f != tokens) {
        for (n, line) in std::fs::read_to_string(file).unwrap().lines().enumerate() {
            // `Color32` as a type is fine; any constructor or named constant is not.
            let bad = line.contains("Color32::")
                || line.contains("Rgba::")
                || line.contains("Hsva")
                || line.contains("hex_color!")
                || line.contains("Color32(")
                || has_hex_literal(line)
                || line.contains("from_gray")
                || line.contains("from_black_alpha")
                || line.contains("from_white_alpha");
            if bad {
                hits.push(format!("{}:{}: {}", file.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "colors outside theme.rs:\n{}",
        hits.join("\n")
    );
}

/// The rest of the kit's spacing and radius scales. DESIGN.md lists each whole scale, so these stay
/// with no use yet. Take a name out of this list when the UI starts to use it.
const KIT_SCALE_REST: &[&str] = &["RADIUS_CHIP", "SPACE_7", "SPACE_9", "SPACE_10"];

#[test]
fn no_unused_theme_tokens() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for dir in [src.clone(), repo_root().join("crates/app/src")] {
        rust_files(&dir, &mut files);
    }
    // Tests do not count: a token that only a test reads draws nothing.
    let mut used = std::collections::BTreeSet::new();
    for file in files.iter().filter(|f| **f != src.join("theme.rs")) {
        for line in std::fs::read_to_string(file).unwrap().lines() {
            let code = line.split("//").next().unwrap();
            for tail in code.split("theme::").skip(1) {
                let end = tail
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(tail.len());
                used.insert(tail[..end].to_owned());
            }
        }
    }
    // The dark palette is read through `theme::now()`, so its consts have no use by name.
    let palette: Vec<String> = theme::DARK
        .colors()
        .iter()
        .map(|(name, _)| name.to_uppercase().replace('-', "_"))
        .collect();
    let text = std::fs::read_to_string(src.join("theme.rs")).unwrap();
    let tokens: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("pub const ")?.split_once(':'))
        // The palettes and the tables that mirror DESIGN.md are not tokens.
        .filter(|(_, kind)| !kind.starts_with(" &[") && !kind.starts_with(" Palette"))
        .map(|(name, _)| name)
        .collect();
    assert!(tokens.len() > 100, "the scan found {}", tokens.len());
    let unused: Vec<&&str> = tokens
        .iter()
        .filter(|t| !used.contains(**t) && !palette.iter().any(|p| p == *t))
        .filter(|t| !KIT_SCALE_REST.contains(t))
        .collect();
    assert!(unused.is_empty(), "no use outside theme.rs: {unused:?}");
    for t in KIT_SCALE_REST {
        assert!(tokens.contains(t), "{t} is not a token");
        assert!(!used.contains(*t), "{t} has a use now");
    }
}

#[test]
fn scanner_detects_hex_literals() {
    assert!(has_hex_literal("let c = \"#4cc2d9\";"));
    assert!(has_hex_literal("// #fff"));
    assert!(!has_hex_literal("#[derive(Debug)]"));
    assert!(!has_hex_literal("r#\"raw\"#"));
}

/// Belay neutrals lean a little blue (the kit's own greys); this bounds the lean.
fn chroma(c: Color32) -> u8 {
    c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b())
}

#[test]
fn theme_only_status_colors_have_a_hue() {
    for (name, c) in theme::COLORS {
        if theme::PICTURE_CHROMA_COLORS.contains(name) {
            continue;
        }
        if theme::CHROMA_COLORS.contains(name) {
            assert!(chroma(*c) > 24, "{name} is listed as chroma but is neutral");
        } else {
            assert!(
                chroma(*c) <= 24,
                "{name} has a hue but is not a status color"
            );
        }
    }
    for name in theme::CHROMA_COLORS {
        assert!(
            theme::COLORS.iter().any(|(n, _)| n == name),
            "{name} is not a token"
        );
    }
}

#[test]
fn caption_tokens_are_in_both_files() {
    let fm = front_matter();
    let colors = group(&fm, "colors");
    let want = [
        ("ap-caption-white", theme::AP_CAPTION_WHITE),
        ("ap-caption-yellow", theme::AP_CAPTION_YELLOW),
        ("ap-caption-box", theme::AP_CAPTION_BOX),
    ];
    for (name, value) in want {
        let listed = colors
            .get(name)
            .unwrap_or_else(|| panic!("DESIGN.md has no {name}"));
        assert_eq!(parse_hex(listed), value, "{name}");
        assert!(
            theme::COLORS.iter().any(|(n, v)| *n == name && *v == value),
            "theme::COLORS has no {name}"
        );
    }
    // Picture colors with a hue are those of captions and view aids, and each is a token.
    for name in theme::PICTURE_CHROMA_COLORS {
        assert!(
            ["ap-caption-", "ap-false-", "ap-peak-"]
                .iter()
                .any(|p| name.starts_with(p)),
            "{name}"
        );
        assert!(colors.contains_key(*name), "{name}");
    }
}

#[test]
fn theme_uses_belay_dark_values() {
    let want: &[(&str, &str)] = &[
        ("surface-base", "#0f1012"),
        ("surface-sunken", "#0f1012"),
        ("surface-raised", "#17191c"),
        ("surface-overlay", "#17191c"),
        ("surface-control", "#24272c"),
        ("surface-hover", "#30343a"),
        ("edge-soft", "#30343a"),
        ("edge", "#6b727c"),
        ("edge-hard", "#000000"),
        ("shadow-rim", "#5a616b"),
        ("shadow-block", "#000000cc"),
        ("text", "#ffffff"),
        ("text-muted", "#a9b0ba"),
        ("text-disabled", "#ffffff5c"),
        ("accent", "#45bdf0"),
        ("accent-hover", "#7dd1f5"),
        ("current", "#ffffff"),
        ("latch", "#a9b0ba"),
        ("text-on-latch", "#17191c"),
        ("status-warn", "#facc15"),
        ("status-warn-fill", "#facc15"),
        ("lamp-warn", "#facc15"),
        ("status-error", "#ff7b7f"),
        ("lamp-error", "#ff5257"),
        ("status-idle", "#c59bff"),
        ("lamp-idle", "#b57bff"),
        ("status-info", "#45bdf0"),
        ("confirm", "#5ccf8f"),
    ];
    for (name, hex) in want {
        let got = theme::COLORS
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no token {name}"));
        assert_eq!(got.1, parse_hex(hex), "{name}");
    }
    // Meter and picture colors have no Belay token, so they carry the app prefix.
    for (name, _) in theme::COLORS {
        let belay = want.iter().any(|(n, _)| n == name);
        let app = name.starts_with("ap-");
        assert!(
            belay || app || *name == "text-on-accent",
            "{name} is neither a Belay token nor an ap- token"
        );
    }
    let space: Vec<f32> = theme::SPACING.iter().map(|(_, v)| *v).collect();
    assert_eq!(
        space,
        [2.0, 4.0, 7.0, 9.0, 14.0, 16.0, 18.0, 22.0, 28.0, 38.0]
    );
    assert_eq!(theme::CONTROL_H, 36.0);
    assert_eq!(theme::AP_TRANSPORT_H, 64.0);
    assert_eq!(theme::RADIUS_CONTROL, 8.0);
    assert_eq!(theme::RADIUS_PANEL, 10.0);
    assert_eq!(theme::RADIUS_MARK, 4.0);
    assert_eq!(theme::scroll_style().bar_width, 10.0);
}

fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn text_pairs_meet_contrast_minimums() {
    let surfaces = [
        theme::SURFACE_BASE,
        theme::SURFACE_RAISED,
        theme::SURFACE_CONTROL,
    ];
    for text in [
        theme::TEXT,
        theme::TEXT_MUTED,
        theme::STATUS_WARN,
        theme::STATUS_ERROR,
        theme::STATUS_IDLE,
        theme::STATUS_INFO,
        theme::ACCENT,
    ] {
        for bg in surfaces {
            let ratio = contrast(text, bg);
            assert!(ratio >= 4.5, "{text:?} on {bg:?} is {ratio:.2}:1");
        }
    }
    // Ink on a latched or accent fill must stay readable too.
    for (text, bg) in [
        (theme::TEXT_ON_LATCH, theme::LATCH),
        (theme::TEXT_ON_ACCENT, theme::ACCENT),
    ] {
        assert!(contrast(text, bg) >= 4.5, "{text:?} on {bg:?}");
    }
}

#[test]
fn contrast_formula_matches_known_values() {
    assert!(
        (contrast(Color32::from_rgb(255, 255, 255), Color32::from_rgb(0, 0, 0)) - 21.0).abs()
            < 1e-9
    );
    assert!(
        (contrast(theme::TEXT_MUTED, theme::SURFACE_BASE) - 8.7).abs() < 0.1,
        "DESIGN.md says 8.7:1"
    );
}

#[test]
fn theme_applies_to_egui() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let style = ctx.style_of(egui::Theme::Dark);
    let v = &style.visuals;

    assert_eq!(style.animation_time, 0.0);
    let block = theme::DARK.overlay_shadow();
    assert_eq!(v.popup_shadow, block);
    assert_eq!(v.window_shadow, block);

    let allowed: Vec<egui::CornerRadius> = theme::RADII
        .iter()
        .map(|(_, r)| egui::CornerRadius::same(*r as u8))
        .collect();
    let w = &v.widgets;
    let radii = [
        v.window_corner_radius,
        v.menu_corner_radius,
        w.noninteractive.corner_radius,
        w.inactive.corner_radius,
        w.hovered.corner_radius,
        w.active.corner_radius,
        w.open.corner_radius,
    ];
    for r in radii {
        assert!(allowed.contains(&r), "corner radius {r:?} is not a token");
    }
    for state in [
        &w.noninteractive,
        &w.inactive,
        &w.hovered,
        &w.active,
        &w.open,
    ] {
        assert_eq!(state.expansion, 0.0);
    }

    assert!(v.dark_mode);
    assert_eq!(v.panel_fill, theme::SURFACE_RAISED);
    assert_eq!(v.extreme_bg_color, theme::SURFACE_BASE);
    assert_eq!(w.inactive.weak_bg_fill, theme::SURFACE_CONTROL);
    assert_eq!(w.hovered.weak_bg_fill, theme::SURFACE_HOVER);
    assert_eq!(w.active.bg_stroke.color, theme::TEXT);
    assert_eq!(w.inactive.bg_stroke.color, theme::EDGE);
    assert_eq!(v.selection.bg_fill, theme::ACCENT);
    assert_eq!(style.spacing.interact_size.y, theme::CONTROL_H);

    assert_eq!(
        style.text_styles[&egui::TextStyle::Body].size,
        theme::BODY.size
    );
    assert_eq!(
        style.text_styles[&egui::TextStyle::Button].size,
        theme::BUTTON.size
    );
    assert_eq!(
        style.text_styles[&egui::TextStyle::Heading].size,
        theme::TIMECODE.size
    );
    assert_eq!(
        style.text_styles[&egui::TextStyle::Monospace].family,
        egui::FontFamily::Monospace
    );
}

#[test]
fn theme_applies_dark_even_if_os_prefers_light() {
    let ctx = egui::Context::default();
    ctx.set_theme(egui::ThemePreference::Light);
    theme::apply(&ctx);
    // Each slot holds our own style, so egui's own light style never shows.
    assert_eq!(
        ctx.style_of(egui::Theme::Dark).visuals.panel_fill,
        theme::SURFACE_RAISED
    );
    assert_eq!(
        ctx.style_of(egui::Theme::Light).visuals.panel_fill,
        theme::LIGHT.surface_raised
    );
    assert_eq!(ctx.theme(), egui::Theme::Dark);
}

#[test]
fn theme_matches_design_md_for_light() {
    let fm = front_matter();
    let colors = group(&fm, "colors-light");
    let light = theme::LIGHT.colors();
    assert_eq!(
        colors.keys().cloned().collect::<Vec<_>>(),
        names_of(&light),
        "light color token sets differ"
    );
    for (name, value) in &light {
        assert_eq!(*value, parse_hex(colors[*name]), "light color {name}");
    }
    // The light set has the same names as the dark chrome set.
    let dark = theme::DARK.colors();
    assert_eq!(names_of(&dark), names_of(&light));
}

#[test]
fn dark_palette_is_the_dark_tokens() {
    for (name, value) in theme::DARK.colors() {
        let token = theme::COLORS.iter().find(|(n, _)| *n == name).unwrap().1;
        assert_eq!(value, token, "{name}");
    }
}

fn text_contrast_at_least_4_5(p: &theme::Palette) {
    let surfaces = [
        ("surface-base", p.surface_base),
        ("surface-raised", p.surface_raised),
        ("surface-overlay", p.surface_overlay),
        ("surface-control", p.surface_control),
        ("surface-hover", p.surface_hover),
    ];
    let inks = [
        ("text", p.text),
        ("text-muted", p.text_muted),
        ("accent", p.accent),
        ("accent-hover", p.accent_hover),
        ("status-warn", p.status_warn),
        ("status-error", p.status_error),
        ("status-idle", p.status_idle),
        ("status-info", p.status_info),
        ("confirm", p.confirm),
    ];
    for (sn, surface) in surfaces {
        for (tn, ink) in inks {
            let c = contrast(ink, surface);
            // Warn text on `surface-hover` is the one 3:1 case (DESIGN.md); see its own test.
            let min = if tn == "status-warn" && sn == "surface-hover" && p == &theme::LIGHT {
                3.0
            } else {
                4.5
            };
            assert!(c >= min, "{tn} on {sn}: {c:.2}:1");
        }
    }
    // Ink on a fill.
    for (name, ink, fill) in [
        ("text-on-accent", p.text_on_accent, p.accent),
        ("text-on-latch", p.text_on_latch, p.latch),
    ] {
        let c = contrast(ink, fill);
        assert!(c >= 4.5, "{name}: {c:.2}:1");
    }
}

#[test]
fn light_text_contrast_is_at_least_4_5() {
    text_contrast_at_least_4_5(&theme::LIGHT);
}

#[test]
fn dark_text_contrast_is_at_least_4_5() {
    text_contrast_at_least_4_5(&theme::DARK);
}

#[test]
fn picture_surround_stays_dark_in_light_theme() {
    // The ap- tokens have one value for both themes. The surround is a mid-dark grey, not black.
    assert_eq!(
        theme::AP_VIDEO_SURROUND,
        Color32::from_rgb(0x2a, 0x2c, 0x30)
    );
    assert_eq!(theme::AP_FULLSCREEN_SURROUND, Color32::BLACK);
    let fm = front_matter();
    assert!(
        group(&fm, "colors-light")
            .keys()
            .all(|k| !k.starts_with("ap-")),
        "an ap- token has a light value"
    );
    assert!(luminance(theme::AP_VIDEO_SURROUND) < 0.05);
    // Alpha backdrops are picture, not chrome: they do not follow the theme either.
    assert_eq!(theme::AP_ALPHA_BLACK, Color32::BLACK);
    assert_eq!(theme::AP_ALPHA_WHITE, Color32::WHITE);
}

#[test]
fn system_theme_follows_the_os() {
    use egui::Theme;
    use theme::ThemeSetting;
    assert_eq!(ThemeSetting::System.resolve(Theme::Light), Theme::Light);
    assert_eq!(ThemeSetting::System.resolve(Theme::Dark), Theme::Dark);
    assert_eq!(ThemeSetting::Dark.resolve(Theme::Light), Theme::Dark);
    assert_eq!(ThemeSetting::Light.resolve(Theme::Dark), Theme::Light);

    // The context follows a change of the OS theme without a restart.
    let ctx = egui::Context::default();
    let frame = |ctx: &egui::Context, os: Theme| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                system_theme: Some(os),
                ..Default::default()
            },
            |_| {},
        );
        out.textures_delta.clear();
    };
    theme::apply_setting(&ctx, ThemeSetting::System);
    for os in [Theme::Light, Theme::Dark] {
        frame(&ctx, os);
        assert_eq!(ctx.theme(), os);
        assert_eq!(ctx.global_style().visuals.dark_mode, os == Theme::Dark);
    }
    theme::apply_setting(&ctx, ThemeSetting::Light);
    frame(&ctx, Theme::Dark);
    assert_eq!(ctx.theme(), Theme::Light);
    assert_eq!(
        ctx.global_style().visuals.panel_fill,
        theme::LIGHT.surface_raised
    );
}

#[test]
fn state_colors_keep_their_text_labels_in_light() {
    let p = &theme::LIGHT;
    // Text uses the text-safe hue, and a lamp or fill is never read as text.
    assert_ne!(p.status_warn, p.lamp_warn);
    assert_ne!(p.status_error, p.lamp_error);
    assert_ne!(p.status_warn, p.status_warn_fill);
    // A fill of the warn color carries dark ink.
    assert!(contrast(theme::AP_VIDEO_SURROUND, p.status_warn_fill) >= 4.5);
    // Warn and error stay apart from the neutrals and from each other, so the label is a second
    // signal and not the only one.
    assert_ne!(p.status_warn, p.status_error);
    assert_ne!(p.status_warn, p.text);
    // Each caution word still has a label that the state color goes with.
    for w in [
        anyplay_ui::labels::NOT_SET,
        anyplay_ui::labels::ASSUMED,
        anyplay_ui::labels::VFR,
    ] {
        assert!(!w.is_empty());
        assert!(anyplay_ui::caution::color(w).is_some(), "{w}");
    }
}

#[test]
fn light_status_warn_follows_belay_0_2_3() {
    assert_eq!(theme::LIGHT.status_warn, parse_hex("#7e5e01"));
    let fm = front_matter();
    assert_eq!(group(&fm, "colors-light")["status-warn"], "#7e5e01");
    // Dark warn, its fill and its lamp are one yellow (v0.2.4).
    assert_eq!(theme::DARK.status_warn, parse_hex("#facc15"));
    assert_eq!(theme::DARK.status_warn_fill, parse_hex("#facc15"));
    assert_eq!(theme::DARK.lamp_warn, parse_hex("#facc15"));
    assert_eq!(theme::LIGHT.status_warn_fill, parse_hex("#facc15"));
    assert_eq!(theme::LIGHT.lamp_warn, parse_hex("#facc15"));
}

#[test]
fn warn_text_meets_contrast_with_the_hover_exception() {
    let p = &theme::LIGHT;
    for (name, surface) in [
        ("surface-base", p.surface_base),
        ("surface-raised", p.surface_raised),
        ("surface-overlay", p.surface_overlay),
        ("surface-control", p.surface_control),
    ] {
        let c = contrast(p.status_warn, surface);
        assert!(c >= 4.5, "status-warn on {name}: {c:.2}:1");
    }
    // On surface-hover the text is large bold caption text with a word, so 3:1 is the floor.
    let hover = contrast(p.status_warn, p.surface_hover);
    assert!(
        (3.0..4.5).contains(&hover),
        "status-warn on surface-hover: {hover:.2}:1"
    );
    // The exception is for warn only: dark warn and every other ink keep 4.5:1 everywhere.
    for (name, surface) in [
        ("surface-hover", theme::DARK.surface_hover),
        ("surface-base", theme::DARK.surface_base),
    ] {
        assert!(
            contrast(theme::DARK.status_warn, surface) >= 4.5,
            "dark warn on {name}"
        );
    }
}

fn assert_rim_and_shadow<S>(h: &egui_kittest::Harness<S>, what: &str) {
    let rim = common::shapes(h).into_iter().any(|s| {
        matches!(s, egui::Shape::Rect(r)
        if r.stroke.color == theme::SHADOW_RIM && r.stroke.width == 1.0
            && r.fill == theme::SURFACE_OVERLAY)
    });
    assert!(rim, "{what}: no 1 px shadow-rim on the overlay");
    let hard = common::shapes(h).into_iter().any(|s| {
        matches!(s, egui::Shape::Rect(r)
        if r.stroke.color == theme::EDGE_HARD && r.fill == theme::SURFACE_OVERLAY)
    });
    assert!(!hard, "{what}: an overlay keeps the edge-hard rim");
    let soft = common::shapes(h).into_iter().any(|s| {
        matches!(s, egui::Shape::Rect(r)
        if r.fill == theme::SHADOW_BLOCK && r.blur_width == 24.0)
    });
    assert!(soft, "{what}: no soft shadow");
}

#[test]
fn overlays_use_the_shadow_rim() {
    use anyplay_ui::widgets::menu::{Item, Menu};
    // A menu.
    let anchor = egui::Rect::from_min_size(egui::pos2(100.0, 20.0), egui::vec2(120.0, 36.0));
    let mut h = egui_kittest::Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            anyplay_ui::fonts::install(ctx);
        })
        .build_ui(move |ui| {
            Menu::new(ui.scope_id().with("rim_menu"), anchor)
                .items(vec![Item::new("One"), Item::new("Two")])
                .show(ui);
        });
    h.run();
    h.run();
    assert_rim_and_shadow(&h, "menu");

    // The settings panel.
    let mut h = common::harness(
        anyplay_ui::testing::normal_file(),
        [1440.0, 900.0],
        |r| r.top_bar,
        anyplay_ui::panels::top_bar::show,
    );
    h.run();
    egui_kittest::kittest::Queryable::get_by_label(&h, anyplay_ui::labels::SETTINGS).click();
    h.run();
    h.run();
    assert_rim_and_shadow(&h, "settings panel");

    // The shortcuts panel.
    let mut vm = anyplay_ui::testing::normal_file();
    vm.shortcuts = vec![anyplay_ui::model::ShortcutRow {
        what: "ACTION".into(),
        keys: "Cmd+1".into(),
    }];
    let mut shell = anyplay_ui::shell::Shell::default();
    shell.view.shortcuts_open = true;
    let mut h = egui_kittest::Harness::builder()
        .with_size([1280.0, 720.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            anyplay_ui::fonts::install(ctx);
        })
        .build_ui_state(
            |ui, (shell, vm): &mut (anyplay_ui::shell::Shell, anyplay_ui::model::ViewModel)| {
                let _ = shell.show(ui, vm);
            },
            (shell, vm),
        );
    h.run();
    h.run();
    assert_rim_and_shadow(&h, "shortcuts panel");
}

#[test]
fn overlay_shadow_is_soft_and_follows_the_theme() {
    let dark = theme::DARK.overlay_shadow();
    assert_eq!((dark.offset, dark.blur, dark.spread), ([0, 8], 24, 0));
    assert_eq!(dark.color, parse_hex("#000000cc"));
    assert_eq!(dark.color.a(), 204, "black at 0.8");
    let light = theme::LIGHT.overlay_shadow();
    assert_eq!((light.offset, light.blur, light.spread), ([0, 8], 24, 0));
    assert_eq!(light.color, parse_hex("#17191c24"));
    assert_eq!(theme::DARK.shadow_rim, parse_hex("#5a616b"));
    assert_eq!(theme::LIGHT.shadow_rim, parse_hex("#a9b0ba"));
    // Egui's own overlay styles use it, one per theme.
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for (t, p) in [
        (egui::Theme::Dark, &theme::DARK),
        (egui::Theme::Light, &theme::LIGHT),
    ] {
        let v = ctx.style_of(t).visuals.clone();
        assert_eq!(v.popup_shadow, p.overlay_shadow());
        assert_eq!(v.window_shadow, p.overlay_shadow());
        assert_eq!(v.window_stroke.color, p.shadow_rim);
    }
    // During a theme fade the shadow is the blend, like every other color.
    let mid = theme::DARK.lerp(&theme::LIGHT, 0.5);
    let s = mid.overlay_shadow();
    assert_eq!((s.offset, s.blur), ([0, 8], 24));
    assert!(
        s.color.a() < dark.color.a() && s.color.a() > light.color.a(),
        "{:?}",
        s.color
    );
    assert_ne!(mid.shadow_rim, theme::DARK.shadow_rim);
    assert_eq!(theme::DARK.lerp(&theme::LIGHT, 0.0).overlay_shadow(), dark);
    assert_eq!(theme::DARK.lerp(&theme::LIGHT, 1.0).overlay_shadow(), light);
}

#[test]
fn every_color_constant_is_a_design_token() {
    // `theme_matches_design_md_for_dark` compares the COLORS table, so a color that is not in the
    // table is compared with nothing.
    const NOT_TOKENS: [&str; 2] = [
        // Black around the picture in fullscreen, and the tint that changes nothing.
        "AP_FULLSCREEN_SURROUND",
        "SCOPE_TEXTURE_TINT",
    ];
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/theme.rs"))
            .unwrap();
    let declared: Vec<&str> = source
        .lines()
        .filter_map(|l| l.trim().split_once("const ")?.1.split_once(": Color32 ="))
        .map(|(name, _)| name)
        .collect();
    assert!(declared.len() >= theme::COLORS.len(), "{declared:?}");
    for name in declared {
        let token = name.to_lowercase().replace('_', "-");
        assert!(
            NOT_TOKENS.contains(&name) || theme::COLORS.iter().any(|(t, _)| *t == token),
            "{name} is not in COLORS"
        );
    }
    assert_eq!(theme::AP_FULLSCREEN_SURROUND, Color32::BLACK);
    assert_eq!(theme::SCOPE_TEXTURE_TINT, Color32::WHITE);
}
