# 062 Show "no audio" on the meters, not as an alarm

## Goal

A file with no audio track does not raise an alarm. The meter area says NO AUDIO in grey text.

## Owns

- `crates/ui/src/model.rs` (remove `FaultKind::NoAudioInFile`; add `Audio::no_audio: bool` or derive it from an empty channel list)
- `crates/ui/src/panels/meters.rs` (the note, centred in the meter area, secondary text)
- `crates/ui/src/panels/loudness.rs` (cells show no value)
- `crates/app/src/faults.rs` and `crates/app/src/audio.rs` (stop raising the fault)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`
- `docs/SPEC.md` section 9 (move NO AUDIO IN FILE out of the alarm list) and 7.5

## Depends on

Nothing.

## Parallel with

Rebase after 061 or 066 if either lands first; all three touch meters or alarms.

## Acceptance tests

- `no_audio_file_raises_no_fault` (app)
- `meters_show_no_audio_note`: an empty channel list draws the NO AUDIO note in the grey secondary color, not amber.
- `loudness_cells_blank_without_audio`
- `no_audio_is_not_a_fault_kind`: a compile-level check that the variant is gone (an exhaustive match test).
