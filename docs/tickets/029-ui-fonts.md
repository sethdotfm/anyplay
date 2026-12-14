# 029 Assets: bundle the Atkinson Hyperlegible fonts

## Goal

Put the Atkinson Hyperlegible Next and Atkinson Hyperlegible Mono TTF files in `assets/fonts/` with their license, and load them into egui.

## Owns

- `assets/fonts/*.ttf`, `assets/fonts/OFL.txt`, `assets/fonts/README.md` (source URL, version, hashes)
- `crates/ui/src/fonts.rs`

## Depends on

002

## Parallel with

001, 028, and every non-UI ticket.

## Acceptance tests

- `fonts_load`: `fonts::install(ctx)` registers the Next family as proportional and the Mono family as monospace, and a text layout call succeeds with each.
- `fonts_weights_present`: Regular (400) and SemiBold (600) exist for both families, because DESIGN.md uses both.
- `fonts_have_required_glyphs`: Both families have the digits, the basic Latin letters, and the characters that labels use: minus sign, multiplication sign, middle dot, tilde, plus.
- `fonts_license_present`: `OFL.txt` exists and the README hashes match the files.
- `fonts_size_budget`: The font files total under 1.5 MB.

## Notes

- Take the fonts from the Braille Institute's release or Google Fonts, and record the source URL and version in the README.
- The files are SIL OFL 1.1 and can ship in the package. Ticket 051 and 052 include `OFL.txt`.
- If only variable fonts are available, check that egui renders weight 600 from them. If not, use static instances.
