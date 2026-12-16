# 114 Add caption support

## Goal

The operator sees the captions of a file on the picture and can check them: embedded CEA-608/708, container caption tracks and sidecar files, with a control to show or hide them and to pick the track, and a CAPTIONS section that lists each track and its cues.

## Design

Words: in this ticket a "caption track" is a track of caption or subtitle text or bitmaps, and a "cue" is one timed caption. The labels over values in the UI stay "captions" in the SPEC sense; the UI word for the feature is CAPTIONS. Add **Caption track**, **Cue** and **Sidecar** to `docs/GLOSSARY.md`.

**What loads**

| Kind | Source | Notes |
| --- | --- | --- |
| Embedded 608/708 | H.264, HEVC and MPEG-2 video (A/53 side data) | FFmpeg `ccaption` decoder, mpv `sub-create-cc-track`. Shows CC1 to CC4 or a 708 service (SERVICE 1 to 6). |
| Container text | mov_text (MP4/MOV), SRT (Matroska), ASS/SSA, WebVTT | Rendered by libass inside mpv. |
| Container bitmap | DVD (`dvdsub`), PGS (`pgssub`), DVB (`dvbsub`) | Rendered as images. Style settings do not apply (SPEC row says so). |
| Sidecar | `.srt`, `.vtt`, `.ass`, `.scc` with the same base name in the same folder | Load at open. `sub-auto` stays `no`; `app` finds the files and calls `sub-add` so the rule is in one tested place. |
| OPEN CAPTIONS | Any sidecar type, chosen in the file dialog | Adds a track named by its file. |

- `sub-create-cc-track` is set at open so 608/708 shows as a track. A 608 track exists in the header only if the stream carries it, and the header probe cannot see it; the track list from mpv (`track-list`) is the truth and the fact strip and the section update when mpv reports it (first frames). State this in SPEC: embedded 608/708 appears after the first frames, not at open.
- libass: `deps/versions.toml` already builds libass 0.17.5 with CoreText and DirectWrite and no fontconfig. Confirm with a long test that mpv renders a text cue. The caption font is the bundled Atkinson Hyperlegible, passed with `sub-fonts-dir` and `sub-font`, so no system font lookup is needed. If a build has no libass, add it with the reason and the package-size check in the commit message (budgets: 45 MB deps, 60 MB app). Expected size change: none.
- Header probe lists tracks only. Cue counting and the first and last cue timecode come from ANALYZE FILE (the packet scan reads subtitle packets with `ffprobe -show_packets -select_streams s`). A bitmap track counts packets as cues. A 608/708 track counts from the decoded frames in the scan; if the scan cannot count it, the count shows NOT IN HEADER and the ticket report says so.
- Deps: add only what ticket 091 lacks. 091 widens the build to every native decoder, demuxer and parser, so `ccaption`, `dvdsub`, `pgssub`, `dvbsub` and the `srt`, `webvtt`, `ass`, `scc` demuxers are expected to be in it. Build this ticket's branch on 091 and rebase on it after it merges. If 091 lacks any of them, add them to `deps/versions.toml` with the size change in the commit message. Until 091 merges, the tests that need the new decoders are `long` and skip on a build that lacks them with a message, never pass silently.

**Control (no new permanent control)**

- Key `C` shows or hides the captions. Key `Shift+C` picks the next track (the last track goes to OFF). Both work with the picture focused, in file mode only. The keys go in the shortcuts panel of ticket 106; this ticket records them in `docs/SPEC.md` and sends them to 106's owner in the report.
- The VIDEO tab gains a CAPTIONS section (below the video track rows, scrolled to by a press on the fact-strip tag). At the top: a `SHOW` `OFF` `ON` joined control (latched segment style). Under it one row per caption track; a press on a row selects it, the selected row has the latch mark. A button `OPEN CAPTIONS` ends the section.
- A change shows on the picture at once, also when paused.
- Selecting a track while OFF turns captions ON.

**Fact strip**

- A tag on the CODEC cell, next to ALPHA: `CC 3` where 3 is the count of caption tracks. Hidden at zero. Grey (it is a fact). A press opens the VIDEO tab at CAPTIONS. No cell is added (the strip is full at 1280).

**CAPTIONS section rows** (28 px rows, name at left, value at right in Mono)

Per track: a heading line with the track number and a short name (`CAPTIONS 1 · CC1`, `CAPTIONS 2 · SRT`), then rows FORMAT, LANGUAGE, CHANNEL (CC1 to CC4) or SERVICE (708), CUES, FIRST CUE, LAST CUE, DEFAULT, FORCED.

- FORMAT is a fixed short table in `anyplay-probe` (CEA-608, CEA-708, SRT, MOV TEXT, ASS, WEBVTT, SCC, DVD BITMAP, PGS BITMAP, DVB BITMAP).
- LANGUAGE is the ISO 639 code and the English name (`eng · English`), from the table in `crates/probe/src/language.rs` that this ticket adds and ticket 115 reuses. A missing tag, `und` or an empty value shows UNDEFINED in `status-warn` (yellow). A code that is not in the table shows the code and UNKNOWN CODE in yellow. `zxx` is a real value (NO LINGUISTIC CONTENT), not yellow.
- CUES, FIRST CUE, LAST CUE are NOT IN HEADER (yellow) until ANALYZE FILE; after it they show the values with the ANALYZED label. First and last cue are file timecode.
- A track with no cues after ANALYZE FILE shows `0` with the tag `NO CUES` in `status-warn` (yellow) and the text label. It is not red and adds no sidebar entry. Add `NO CUES` to the caution list in `crates/ui/src/caution.rs` and SPEC 9 (caution values).
- A sidecar track shows its file name in a SOURCE row. A track the player cannot decode shows its codec and the tag `NOT SUPPORTED` (yellow).

**Settings** (SETTINGS panel; persist in the settings file)

The panel gets four caption rows under the existing rows, in a block headed CAPTIONS, and scrolls inside the window when it is taller than the space under the top bar (the panel shell is shared with 095, 104 and 111; add the scroll once and test it at 1280 x 720).

| Name | Control | Default |
| --- | --- | --- |
| CAPTIONS | `OFF` `ON`, joined 72 px segments. Applies at the next open and to the SHOW control at once. | ON |
| SIZE | `S` `M` `L` `XL` (mpv `sub-scale` 0.75, 1.0, 1.5, 2.0 on a base of 1.0 at 1080 lines) | M |
| STYLE | three lines: TEXT (`WHITE` `YELLOW` `GREEN` `CYAN`), BOX (`OFF` `ON` and `25%` `50%` `75%` `100%` for opacity), OUTLINE (`OFF` `ON`) | WHITE, BOX ON 75%, OUTLINE ON |
| POSITION | `FILE` `BOTTOM` `TOP` | FILE |

- STYLE and SIZE apply to plain text (SRT, WebVTT, mov_text, SCC when converted). ASS/SSA keeps the file's own styles. Embedded 608/708 keeps the positions that the stream gives. POSITION `BOTTOM` or `TOP` overrides the position of every text caption, 608/708 included, and keeps it inside title safe: mpv `sub-margin-y` and `sub-margin-x` of 5% of the picture. `FILE` is the only value that leaves 608 positions alone.
- All values come from fixed tables in `crates/ui/src/model.rs` and map to mpv options in `crates/app` (one pure function from the settings to the option list, so a test can check it without libmpv).
- Colors: the caption text colors are picture content, not UI. They are named app tokens in `theme.rs` with the other `ap-` tokens (`ap-caption-white` and so on); `DESIGN.md` owns the values and the ticket adds them in the same commit, since the design owner asked for this feature. The BOX color is black.
- Labels: every new word in `labels.rs` and `approved_words.txt`. New verbs and nouns: CAPTIONS, CAPTION, CUES, CUE, FORMAT, SERVICE, CHANNEL, SIZE, STYLE, BOX, OUTLINE, POSITION, FILE, BOTTOM, TOP, SHOW, OPEN CAPTIONS, NO CUES, NOT SUPPORTED, SOURCE. Check each against the STE table in SPEC 7.13 before use.

**Styling**: Belay rules of `docs/design/ux-revision.md` section H win. Segments latch with `latch`/`text-on-latch`. Yellow is `status-warn` with its word. The picture overlay is only the caption itself (SPEC: the picture has no overlay except ALPHA VIEW and the error text; the captions are the picture's own content).

**Live mode**: no caption tracks. The section and the keys are disabled; the tag is hidden.

**Close frees everything**: the sidecar loads and the cc track leave with the core. `release_loop` covers a file with captions.

## Owns

- `crates/probe/src/` (caption track model, FORMAT table, subtitle packet counting in the scan, `language.rs` ISO 639 table, a `Disposition { default, forced }` on `Track` that 115 reuses)
- `crates/player/src/` (sub tracks, `sub-add`, `sid`, `sub-visibility`, `sub-create-cc-track`, style options)
- `crates/app/src/captions.rs` (new: sidecar finder, settings to options, track state), `crates/app/src/settings.rs`, `crates/app/src/session.rs` (wiring only)
- `crates/ui/src/panels/video_tab.rs`, `crates/ui/src/panels/settings_panel.rs`, `crates/ui/src/panels/fact_strip.rs` (tag only), `crates/ui/src/caution.rs`
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`, `crates/ui/src/theme.rs`, `crates/ui/src/model.rs`, `crates/ui/src/action.rs`
- `xtask/media/captions.toml` (new), `xtask/src/gen_media*` (caption samples)
- `docs/SPEC.md` (sections for captions, settings 7.12, caution list, labels 7.13, remove "Subtitles and captions" from out of scope), `docs/GLOSSARY.md`, `DESIGN.md` (caption tokens only)

## Depends on

091 (decoders and demuxers; add only what its PR lacks and rebase after it merges). 105 and 111 share the settings panel; take whichever merged first as the base.

## Parallel with

115 (both touch `model.rs`, `labels.rs` and `approved_words.txt`; `video_tab.rs` is 114 only and `audio_tab.rs` is 115 only). Land 114 first: it adds the language table and the UNDEFINED caution that 115 uses.

Overlap to report: ticket 107 (S5) also reads `disposition` in `parse.rs`. Whichever lands second keeps one `Disposition` type and drops the other.

## Test media (generated by `cargo xtask gen-media`)

- `captions_srt.mkv`: SRT track in Matroska, three cues, language `eng`.
- `captions_movtext.mp4`: mov_text track, three cues, language `fra`.
- `captions_scc.mp4` and `captions_scc.scc`: a sidecar SCC with the same base name. The SCC is written by the generator from text (no media), so it is text and licence-free.
- `captions_vtt.mp4` and a `.vtt` sidecar, `captions_ass.mkv`: ASS track with one positioned cue.
- `captions_two.mkv`: two SRT tracks (eng, and one with no language tag) for the track pick and the UNDEFINED caution.
- `captions_empty.mkv`: an SRT track with no cues (NO CUES).
- Embedded 608: FFmpeg cannot encode A/53 closed captions into H.264 with a stock build. Commit a fixture only if it is a few KB and freely licensed, otherwise list "embedded CEA-608/708 render" as untested in the report. The model tests use ffprobe and mpv track-list text fixtures for 608 (committed as text).
- Bitmap DVD, PGS and DVB: gen-media cannot make them with the stock encoders either (dvdsub can be encoded; PGS and DVB cannot). Make `captions_dvdsub.mkv` with the `dvdsub` encoder if the generating FFmpeg has it; list PGS and DVB as untested in the report unless a tiny freely licensed fixture exists.

## Acceptance tests

Fast group (no media):

- `caption_format_table_names_every_kind`
- `language_table_maps_639_2_codes_to_english_names`
- `language_table_maps_639_1_and_region_codes`
- `language_und_empty_and_missing_are_undefined`
- `language_unknown_code_is_flagged`
- `language_zxx_is_a_value_not_a_caution`
- `probe_reads_default_and_forced_disposition`
- `caption_tracks_parse_from_ffprobe_json`
- `caption_tracks_parse_from_mpv_track_list`
- `sidecar_finder_matches_same_base_name`
- `sidecar_finder_ignores_other_names_and_kinds`
- `sidecar_finder_orders_srt_vtt_ass_scc`
- `caption_settings_map_to_mpv_options`
- `caption_position_file_keeps_608_positions`
- `caption_position_top_and_bottom_stay_inside_title_safe`
- `caption_settings_persist_and_reload`
- `caption_settings_damaged_value_gives_default`
- `captions_key_c_toggles_show`
- `captions_key_shift_c_cycles_tracks_then_off`
- `caption_keys_do_nothing_in_live_mode`
- `selecting_a_track_while_off_turns_captions_on`
- `fact_strip_cc_tag_shows_track_count`
- `fact_strip_cc_tag_hidden_with_no_tracks`
- `fact_strip_cc_tag_press_opens_captions_section`
- `captions_section_lists_every_track`
- `captions_section_shows_not_in_header_before_analyze`
- `captions_section_shows_cue_count_and_times_after_analyze`
- `captions_section_no_cues_is_a_yellow_caution`
- `captions_section_not_supported_is_a_yellow_caution`
- `captions_section_row_press_selects_track`
- `captions_section_show_segment_latches`
- `captions_section_open_captions_button_sends_action`
- `settings_panel_has_caption_rows`
- `settings_panel_caption_controls_send_actions`
- `settings_panel_scrolls_at_1280_by_720`
- `caution_list_includes_no_cues`
- `caution_list_includes_undefined_and_unknown_code`
- `labels_use_approved_words`
- `theme_matches_design_md`
- `caption_tokens_are_in_both_files`

Long (`#[ignore = "long"]`, run by `cargo xtask test-long`):

- `srt_mkv_lists_a_track_and_renders_a_cue`
- `movtext_mp4_lists_a_track_and_renders_a_cue`
- `ass_mkv_lists_a_track_and_renders_a_cue`
- `scc_sidecar_loads_and_renders_a_cue`
- `vtt_sidecar_loads_and_renders_a_cue`
- `open_captions_adds_a_track`
- `analyze_counts_cues_and_gives_first_and_last_time`
- `empty_caption_track_counts_zero_cues`
- `style_settings_change_the_rendered_caption`
- `position_top_moves_the_caption_up`
- `release_loop_with_captions_frees_everything`
- `embedded_608_track_appears_after_first_frames` (only with a fixture; else not written, and listed untested)

"Renders a cue" means: seek into a cue, read the frame through the render context, and see that the caption area differs from the same frame with captions hidden.

## Done when

The tests above exist with these names and pass in the fast group. The long tests pass in CI on macOS and Windows. The PR report lists what CI proved on Windows and what it did not, and lists as untested every format that has no fixture (embedded 608/708, PGS, DVB unless a fixture was found).
