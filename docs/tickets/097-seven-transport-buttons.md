# 097 Show seven transport buttons

## Goal

The transport band has START, -1, BACKWARD, PAUSE, FORWARD, +1 and END, and BACKWARD and FORWARD step through speeds like J and L.

## Design

- Buttons in order: START, -1 (one frame back), BACKWARD, PAUSE (STOP when playing at 1x is not used: one button, label PAUSE), FORWARD, +1, END.
- FORWARD pressed once plays at 1x. Each further press goes 2x, 4x and so on up to the top speed. BACKWARD does the same in reverse. A press of the other direction first slows (4x, 2x, 1x), then stops, then reverses. This is the J, K, L rule.
- PAUSE holds the picture. A press while paused plays forward at 1x.
- All seven fit at the minimum width of 1280 px beside the speed control; use the fit rule of 075 for the labels.
- The keys J, K, L, Left, Right, Home and End keep working and follow the same rule.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/transport.rs`
- `crates/app/src/keys.rs`
- `crates/player/src/transport.rs` (speed ladder)
- `crates/ui/src/labels.rs`, `docs/SPEC.md` 7.3

## Depends on

Nothing.

## Parallel with

098, 099, 100 touch transport files; do them in order.

## Acceptance tests

- `transport_has_seven_buttons_in_order`
- `seven_buttons_fit_at_1280`
- `forward_press_steps_1_2_4`
- `backward_press_steps_in_reverse`
- `opposite_press_slows_then_stops_then_reverses`
- `pause_press_while_paused_plays_forward`
- `keys_follow_the_same_speed_ladder`
