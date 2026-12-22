# 169 List the captions in a CAPTIONS tab

## Goal

The operator reads the caption file beside the picture: a CAPTIONS tab lists the cues of the selected track, follows play, and seeks on a press. Behaviour is SPEC 7.19.

## Design

- Cue text comes from an ffprobe packet dump (`crates/probe/src/cues.rs`), for tracks in the file and for sidecars. The pinned FFmpeg has no subtitle encoder, and this way the times are the demuxer's, as the player has them. SCC packets are 608 byte pairs, decoded in `cea608.rs` with FFmpeg's parity rule.
- The read is a job through `anyplay-jobs` (`crates/app/src/cue_list.rs`).
- `--tab captions` is a test flag of the app, for `--screenshot`.
- The CC tag opens this tab. The VIDEO tab keeps the track facts; OPEN CAPTION FILE moved from there to the NO CAPTIONS state of this tab.

## Owns

`crates/probe/src/cues.rs`, `cea608.rs`, `crates/app/src/cue_list.rs`, `crates/ui/src/panels/captions_tab.rs`, and the wiring of the tab.

## Depends on

114.

## Acceptance tests

Fast group:

- `cue_reader_reads_srt_text_times_and_line_breaks`
- `cue_reader_reads_ass_dialogue_without_override_tags`
- `cue_reader_reads_mov_text_and_drops_empty_samples`
- `cue_reader_strips_vtt_tags_and_entities`
- `cue_reader_decodes_an_scc_file`
- `cue_reader_follows_roll_up_captions`
- `cue_reader_takes_bad_parity_as_the_player_does`
- `cue_job_waits_for_the_operator_for_a_track_in_the_file`
- `cue_job_reads_a_sidecar_as_the_tab_shows`
- `cue_list_follows_the_track_pick_also_while_off`
- `cue_list_states_with_no_text`
- `closing_the_file_cancels_the_cue_job`
- `a_track_pick_cancels_the_job_of_the_other_track`
- `captions_tab_lists_each_cue_with_timecode_and_line_breaks`
- `captions_tab_press_seeks_to_the_first_frame_of_the_cue`
- `captions_tab_press_marks_that_cue_at_29_97`
- `captions_tab_marks_only_what_is_on_screen_and_holds_its_place_between`
- `captions_tab_follows_during_play_and_glides`
- `captions_tab_jumps_over_a_long_seek`
- `captions_tab_hand_scroll_stops_following_until_play`
- `captions_tab_press_on_a_cue_follows_again`
- `captions_tab_new_track_and_reopened_tab_follow_again`
- `captions_tab_large_list_lays_out_only_the_rows_in_view`
- `captions_tab_settled_and_paused_asks_for_no_repaint`
- `captions_tab_rows_stay_inside_the_list_at_1280_by_720`
- `captions_tab_press_after_a_scroll_stays_on_the_pressed_cue`
- `captions_tab_scroll_up_moves_wrapped_rows_only_by_the_wheel`
- `captions_tab_cancel_ends_a_read`
- `cancel_ends_the_cue_job_until_the_next_ask`
- `captions_tab_rows_stay_readable_while_the_mark_fades`
- `captions_tab_rail_playhead_moves_down_between_cues`
- `captions_tab_rail_press_seeks_and_drag_scrubs`
- `captions_tab_rail_press_holds_only_until_the_player_arrives`
- `captions_tab_rail_shows_seconds_and_frames_under_a_minute_mark`
- `captions_tab_pins_the_minute_of_the_top_row`
- `captions_tab_minute_mark_scrolls_up_and_parks`
- `captions_tab_row_times_sit_under_the_same_digits_of_the_mark`
- `captions_tab_slides_with_a_timeline_scrub`
- `captions_tab_rail_press_holds_while_the_player_is_slow`
- `captions_tab_hover_gives_the_first_and_last_timecode`
- `fonts_fall_back_for_caption_characters`
- `captions_tab_states_with_no_list_say_why`
- `captions_tab_buttons_read_or_open_a_caption_file`
- `tab_labels_fit_at_min_column`
- `tab_flag_takes_a_tab_name`

Long:

- `cue_job_reads_every_text_caption_file`
- `pressing_a_listed_cue_shows_that_cue`
- `cue_times_match_the_player_when_the_file_does_not_start_at_zero`

## Done when

The tests above pass, and the tab works in the window with the caption test files.

Embedded 608/708, DVD, PGS and DVB tracks have no list. Embedded 608/708 and bitmap tracks are tested with model values only.
