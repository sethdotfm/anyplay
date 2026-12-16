# 115 Pick and label audio tracks

## Goal

The operator sees every audio track of a file with its title, language, codec, layout and flags, picks the one that plays, and the meters, the loudness, MONITOR and ANALYZE all follow that pick.

## Design

Words: **Track** and **Channel** keep the GLOSSARY meaning. Add **Active track** (the track, or ALL TRACKS, that plays and that the tap measures) to `docs/GLOSSARY.md`.

**What the AUDIO tab lists**

- One block for each audio track, or one group for a run of like mono tracks (below). Block heading: `TRACK 2 · FRANCAIS` (the title tag if the file gives one, else the English language name, else nothing). The active track's heading has the `latch` mark; the fact strip says which is active too.
- Rows (28 px): TITLE, LANGUAGE, CODEC, CHANNELS, LAYOUT, SAMPLE RATE, BIT DEPTH, DEFAULT, FORCED. The existing rows (channels, layout, rate, depth, bit rate) stay; add TITLE, LANGUAGE, DEFAULT and FORCED.
- LANGUAGE is `eng · English`: the ISO 639 code from the file and the English name, from the table that ticket 114 adds (`crates/probe/src/language.rs`). A missing tag, `und` or an empty value shows `UNDEFINED` in `status-warn` (yellow) with that word as its label; an unknown code shows the code and UNKNOWN CODE in yellow.
- TITLE shows `--` in the normal grey when the file has no title (a fact about the file, as NONE). Only the `title` tag counts; the MOV `handler_name` ("SoundHandler") is not a title.
- DEFAULT and FORCED show `YES` or `NO`. They come from the stream disposition (the `Disposition` that 114 adds to `Track`).
- The existing per-channel results after ANALYZE FILE stay below the blocks.

**Many tracks (8 to 16 mono tracks of MXF and MOV)**

- A group is a run of 4 or more adjacent audio tracks with the same codec, sample rate, bit depth, mono layout and language. One group heading: `TRACKS 1 TO 16 · 16 x MONO PCM 24 bit 48 kHz`. Below it, one 28 px row per track: name `TRACK 5`, value `MONO · UNDEFINED` (Mono font for the numbers). The group is collapsed to its heading when it has 8 or more tracks, and a press on the heading opens or closes it. The active track's row is always shown, also when collapsed (as one extra row under the heading).
- Tracks that do not qualify (different codec, layout or language) are shown as separate blocks, in file order, so mixed files stay readable. A group never reorders tracks.
- The tab scrolls as today. At 16 tracks and 1280 x 720 the collapsed group takes one heading and one row, so the first screen shows the AUDIO TRACK control, the group, and the first rows of the highest peaks.

**AUDIO TRACK control**

- It is in the AUDIO tab, at the top, as a 36 px button with the active track and a caret, 320 px wide at the right of a 56 px row named AUDIO TRACK (the pattern of AUDIO OUTPUT in the settings panel). It opens a list under it. The list rows: one for each track (`TRACK 2 · FRANCAIS · 2 CH`) and, when the file has two or more tracks, `ALL TRACKS` at the end. A long name wraps and the row grows.
- No new permanent control. The control is hidden when the file has one audio track or none, and disabled in live mode.
- A press on a track block heading in the tab also picks that track.
- Key `T` picks the next track in the list order, ending with ALL TRACKS, then the first track again. The key works in file mode with two or more tracks. It is recorded in SPEC and goes to ticket 106's shortcuts panel (report it to 106's owner). The first-choice key is `T`; if a ticket merged earlier uses it, take the next free letter and say so in the report.
- The control and the key are off while a job runs (ANALYZE FILE or ANALYZE RANGE). The hover text then says "Stop the job to change the track." (check each word against the approved list). A job keeps one answer for one track, so a change during a job is not allowed instead of cancelling it silently.
- The choice is for the session. It is not saved in the settings file, and a new open picks the default again. No setting is added.

**Which track is active at open (the default)**

1. If every audio track is mono and there are two or more (the many-mono case, where a track is a channel), ALL TRACKS. The operator then hears and sees the file as one set of channels, as before.
2. Else the track whose disposition has `default`, the first one if several, or the first track if none.

ALL TRACKS exists only with two or more tracks, and is today's behaviour: all tracks merged, channels numbered from 1 across all tracks (GLOSSARY).

**What the active track changes**

- Playing: mpv plays through `lavfi-complex`, so `aid` does not pick the sound. A change stops the tap and starts it again with the list `[active track]` or all tracks (`TapSession::start`, as at open), so `[aidN]` is the only input. If no tap runs (a file whose graph failed), the change sets mpv's `aid` instead, and the meters stay empty as today.
- Position and state: the playhead, play or pause state, speed and IN and OUT do not change. While paused, the change seeks to the current time (`seek 0 exact`) so the new audio fills the pipeline, and shows at once in the meters.
- Channel numbers: with one track active, its channels are numbered from 1 (`CH 1`, `CH 2`). With ALL TRACKS they are numbered across the tracks as now. The meter area caption and the loudness caption name the active track (`LOUDNESS · TRACK 2` for a stereo track with a standard layout; the rule of SPEC 6.2 stays: mono tracks and unnamed layouts measure the monitor pair).
- **Reset on a change** (the same as RESET, plus routes):
  - Meters: peaks, RMS, peak hold, highest peaks since RESET, true peaks, clip lights and the silent-channel state all clear, because the channels are a new set. The meter model is created for the new channel count.
  - Loudness: integrated loudness, true peak and the loudness range restart at the change, and `counted_from` becomes the playhead time (the span line reads `INTEGRATED · FROM <playhead>`). Momentary and short-term show `--` until their windows (0.4 s and 3 s of playback) are full again. A track change never keeps a loudness value of the old track.
  - MONITOR routes and mute and solo: back to the default for the new channel set (`Monitor::default_for`): the first two channels to L and R, a mono track to M, the rest off. Mute and solo clear. The mode row mode (SOLO, MUTE or MONITOR) stays.
  - The faults that the tap raised (CLIP, NO SIGNAL events) stay in the sidebar record: they are history of this session. Silent-channel state is new.
- **MONITOR across tracks**: `lavfi-complex` allows it. With ALL TRACKS the existing graph merges every track (`amerge`, up to the 32 channel limit; channels past it keep `channels_not_shown`), and each channel takes any route, across tracks. With one track active only that track's channels can be routed. This is shown by the meters, so no extra note is needed; the AUDIO TRACK list says `ALL TRACKS` for the case where routes cross tracks.
- **ANALYZE** (`ANALYZE FILE` and `ANALYZE RANGE`): the loudness scan runs on the active track (the same track list goes into the scan graph) and its results are stored with the track name. The results caption in the AUDIO tab and the FILE tab names it: `ANALYZED · TRACK 2`, `ANALYZED · ALL TRACKS`, and `ANALYZED · TRACK 2 · IN 01:10:00:00 TO OUT 01:20:00:00` for a range. After a later change of the active track the old results stay with the caption of the track that was analyzed, so they cannot be read as the new track's. The loudness card (live values) follows the active track at once.
- Fact strip AUDIO cell: when the file has two or more tracks the cell gets the tag `2 TRACKS` (grey), and the value names the active one: `T2 · 2 CH 48 kHz` for a track, `ALL · 16 CH 48 kHz` for all tracks (at most 18 characters, so it fits the 184 px cell at Mono 14 px with the tag). One track keeps the value `2 CH 48 kHz 24 bit` with no tag. NO AUDIO stays as is. The full text is the hover text. A press still opens the AUDIO tab.

**Styling**: Belay rules of `docs/design/ux-revision.md` section H win. The list is an overlay (`surface-overlay`, 10 px radius, rim and shadow). The active row and the group heading use the `latch` mark; yellow is `status-warn` with its word. Every new word goes in `labels.rs` and `approved_words.txt`, and `labels_use_approved_words` must pass: TRACKS, ALL TRACKS, AUDIO TRACK, TITLE, LANGUAGE, DEFAULT, FORCED, UNDEFINED, UNKNOWN CODE, YES, NO.

## Owns

- `crates/probe/src/` (audio language, title and flag rows in the model and parse; the group rule as a pure function; the fact-strip text)
- `crates/app/src/audio_track.rs` (new: the active-track model, the default rule, the track list for the tap and for the scan, the reset)
- `crates/app/src/audio.rs`, `crates/app/src/session.rs`, `crates/app/src/measure.rs` (wiring only; 094 owns `audio.rs`, so keep the diff small and rebase on 094)
- `crates/player/src/tap.rs` (a restart with a new track list; no change to the graph builder)
- `crates/ui/src/panels/audio_tab.rs`, `crates/ui/src/panels/fact_strip.rs` (AUDIO cell only), `crates/ui/src/panels/loudness.rs` (the caption only)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`, `crates/ui/src/model.rs`, `crates/ui/src/action.rs`
- `xtask/media/audio.toml`, `xtask/src/gen_media*` (the new samples)
- `docs/SPEC.md` (sections 6.1, 6.2, 7.5, 7.8, 7.9 and the fact strip), `docs/GLOSSARY.md`

## Depends on

114 (language table, `Disposition`, the UNDEFINED caution word). 094 (the route model and `audio.rs`). 095 is not needed.

## Parallel with

116, 117 (S10) read the loudness source. They must take the active track from the model that this ticket adds (`Audio::active_track`). Tell S10 in the report.

## Test media (generated by `cargo xtask gen-media`)

- `audio_two_langs.mkv`: track 1 English, stereo, a 1 kHz sine at -20 dBFS, title "English", default. Track 2 French, stereo, a 440 Hz sine at -30 dBFS, title "Francais". The levels differ so a long test tells the tracks apart by the meters.
- `audio_untagged.mkv`: one stereo track with no language tag (UNDEFINED), one with `und`.
- `audio_forced.mkv`: two tracks, the second with the forced flag.
- `audio_mono12.mov`: 12 mono PCM 24 bit tracks, each with a different frequency and level, no tags (the many-mono case). The existing `mono16_one_silent.mxf` covers 16 tracks in MXF.
- `gen-media` gains per-track `language`, `title`, `default` and `forced` fields for `[[file.track]]`, written as `-metadata:s:a:N` and `-disposition:a:N`. The FFmpeg that generates the media must keep `title` in Matroska and MOV; the test reads the files back with ffprobe.

## Acceptance tests

Fast group (no media):

- `probe_reads_audio_language_title_and_flags`
- `probe_ignores_handler_name_as_a_title`
- `audio_group_needs_four_like_mono_tracks`
- `audio_group_breaks_on_codec_rate_depth_or_language_change`
- `audio_group_never_reorders_tracks`
- `default_track_is_the_default_flag_else_first`
- `all_mono_tracks_default_to_all_tracks`
- `all_tracks_exists_only_with_two_or_more_tracks`
- `next_track_cycles_tracks_then_all_tracks`
- `track_list_for_the_tap_has_one_track_or_all`
- `track_list_for_the_scan_matches_the_active_track`
- `monitor_routes_cross_tracks_with_all_tracks`
- `monitor_with_one_track_routes_only_that_track`
- `track_change_resets_meters_peaks_and_holds`
- `track_change_resets_integrated_and_counts_from_the_playhead`
- `track_change_shows_no_momentary_value_until_the_window_fills`
- `track_change_resets_routes_to_the_default_for_the_new_channels`
- `track_change_clears_mute_and_solo_and_keeps_the_mode`
- `track_change_keeps_the_playhead_and_the_pause_state`
- `track_change_keeps_the_fault_record`
- `track_change_without_a_tap_sets_aid`
- `track_change_is_refused_while_a_job_runs`
- `analyze_file_runs_on_the_active_track`
- `analyze_results_name_the_track`
- `analyze_range_caption_names_the_track_and_the_range`
- `old_results_keep_the_caption_of_the_analyzed_track`
- `track_choice_is_not_saved_in_the_settings_file`
- `audio_tab_lists_every_track_with_title_language_codec_layout_and_flags`
- `audio_tab_language_shows_code_and_english_name`
- `audio_tab_untagged_language_is_undefined_in_yellow`
- `audio_tab_unknown_language_code_is_yellow`
- `audio_tab_no_title_shows_a_grey_dash`
- `audio_tab_flags_show_default_and_forced`
- `audio_tab_collapses_a_group_of_eight_or_more`
- `audio_tab_group_heading_press_opens_and_closes`
- `audio_tab_collapsed_group_still_shows_the_active_track`
- `audio_tab_sixteen_tracks_fit_at_1280_by_720`
- `audio_track_control_lists_tracks_and_all_tracks`
- `audio_track_control_press_sends_the_pick`
- `audio_track_control_hidden_with_one_track`
- `audio_track_control_disabled_in_live_mode`
- `audio_track_control_disabled_while_a_job_runs`
- `track_heading_press_picks_the_track`
- `audio_track_key_cycles_tracks`
- `audio_track_key_does_nothing_with_one_track`
- `fact_strip_audio_tag_shows_track_count`
- `fact_strip_audio_value_names_the_active_track`
- `fact_strip_audio_value_names_all_tracks`
- `fact_strip_audio_has_no_tag_with_one_track`
- `fact_strip_audio_value_fits_the_cell`
- `loudness_caption_follows_the_active_track`
- `labels_use_approved_words`
- `gen_media_makes_audio_track_samples`

Long (`#[ignore = "long"]`):

- `two_language_mkv_lists_both_tracks`
- `two_language_mkv_defaults_to_the_default_track`
- `two_language_mkv_plays_the_chosen_track` (switch to track 2; after 3 s the meter reads about -30 dBFS, not -20)
- `untagged_mkv_reads_undefined`
- `forced_flag_is_read_from_the_file`
- `mono12_mov_lists_a_group_and_plays_all_tracks`
- `mono16_mxf_routes_a_track_14_channel_to_l` (the `af` string that mpv holds has the route, and the meter for that channel is the one that moves)
- `track_change_during_a_play_resets_integrated_loudness`
- `analyze_names_the_track_it_analyzed`
- `release_loop_with_track_changes_frees_everything`

## Done when

The tests above exist with these names and pass in the fast group. The long tests pass in CI on macOS and Windows. The PR report says what CI proved on Windows and what it did not. It also lists as untested anything with no sample, and answers the MONITOR question: whether `lavfi-complex` lets routes cross tracks (it does with ALL TRACKS, shown by `mono16_mxf_routes_a_track_14_channel_to_l`).
