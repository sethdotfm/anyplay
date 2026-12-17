# 064 Alpha background setting and key/fill split view

## Goal

For a file with an alpha channel the operator can choose what shows behind transparent pixels, and can see the fill and the key side by side.

## Design

- Settings sheet, new row ALPHA BACKGROUND: CHECKERBOARD (default), BLACK, WHITE, GREY. Saved in the settings file.
- A new picture control ALPHA VIEW, shown only when the video has alpha: FILL (normal), KEY (alpha as greyscale), FILL + KEY (split: fill left, key right, each letterboxed in half the picture area). Also bound to a key; pick one free in SPEC 4.3 and add it to the key table.
- A badge "ALPHA" on the picture when the track has alpha.

## Owns

- `crates/ui/src/panels/settings.rs`, `crates/ui/src/action.rs` (`Setting::AlphaBackground`, `Action::SetAlphaView`), `crates/ui/src/model.rs` (additive)
- `crates/app/src/settings.rs`, `crates/app/src/video.rs`
- `crates/player` render path (the key view)
- `xtask/src/gen_media.rs` (a ProRes 4444 clip with a moving alpha matte)
- `deps/versions.toml` only if the chosen path needs filters
- `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/design/mock.html`, `docs/SPEC.md` 7.12 and a new subsection for the alpha view
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`

## Depends on

Nothing. Rebase after 059 if it changed `gen_media.rs`.

## Parallel with

All tickets.

## Acceptance tests

- `settings_alpha_background_round_trips`
- `settings_sheet_sets_alpha_background`
- `alpha_view_control_hidden_without_alpha`
- `alpha_view_cycles_fill_key_split`
- `split_view_rects_letterbox_each_half`
- Long `key_view_shows_alpha_as_grey`: the key view of the generated clip reads white where alpha is 1 and black where it is 0, from the render context.
- Long `alpha_background_shows_behind_transparent_pixels` for each choice.

## Notes

- Spike first (record in the commit body). Two paths: mpv `--alpha=blend` with `--background=color` and `--background-color`, plus a GL pass for the key in the render path; or lavfi filters (`alphaextract`, `split`, `hstack`) which must be added to FFmpeg configure. Prefer the one that keeps the package smaller and the frame time inside SPEC 11.
- VideoToolbox may drop alpha from ProRes 4444. Check `hwdec-current` and fall back to software for alpha tracks if so.
