# 147 Show the hardware decode hint only when the setting is off

## Goal

The PLAYER DROPPED FRAMES entry tells the operator to turn on hardware decode only when they can do it. When the setting is already on, the entry has no hint.

## What the operator sees

On Windows, with HARDWARE DECODE on in the settings, a NotchLC file with alpha drops frames and the sidebar says TURN ON HARDWARE DECODE. The operator cannot act on it.

## Cause

`crates/ui/src/panels/alarm_sidebar.rs` shows the hint when `vm.tabs.video.hardware_decoder` is `None`. That field is the decoder mpv is using now, not the setting. It is `None` when:

- the codec has no hardware decoder (NotchLC, HAP, most intermediates), or
- AnyPlay forces software decode because the track has alpha (`crates/app/src/video.rs`, `needs_software`).

In both cases the setting is on and the hint is wrong.

## Design

- Read the setting (`settings.hardware_decode`) into the view model next to `hardware_decoder`, and gate the hint on the setting.
- Setting off: show the hint as a caution line in `status-warn` yellow, below the entry data. The entry level stays Info (SPEC 7.x); only the hint line has the caution color, and it has its text, so the color is not the only signal.
- Setting on: no hint.
- Update the SPEC line that names the hint.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/alarm_sidebar.rs`
- `crates/ui/src/model.rs` (the setting in the VIDEO tab model)
- `crates/app/src/info.rs` or wherever `hardware_decoder` is filled
- `docs/SPEC.md` (the PLAYER DROPPED FRAMES hint)

## Depends on

Nothing.

## Parallel with

146, 148, 149. 148 also edits `alarm_sidebar.rs`; keep to separate functions or land one after the other.

## Acceptance tests

- `drop_hint_shows_when_hardware_decode_is_off`
- `drop_hint_is_a_caution_line`
- `no_drop_hint_when_hardware_decode_is_on`
- `no_drop_hint_when_alpha_forces_software_decode`
