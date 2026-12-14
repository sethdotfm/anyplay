# 047 App: live mode

## Goal

Connect OPEN CAMERA and the live input bar to `capture` and the live player, with pairing memory and the Failed states for device loss and permission.

## Owns

- `crates/app/src/live.rs`
- Edits `crates/app/src/session.rs`

## Depends on

025, 027, 040, 046

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `open_camera_uses_last_or_first`: Unit, fake capture. The remembered camera wins. If it is absent, the first camera opens.
- `open_camera_no_devices`: Unit. No camera gives the live bar with NO CAMERA FOUND and no player.
- `selector_change_reopens`: Unit. A new audio input closes the session through the release steps and opens the new URL.
- `device_loss_gives_failed`: Unit. The player's camera-disconnected event gives Failed with CAMERA DISCONNECTED and runs the release steps.
- `permission_denied_gives_failed`: Unit. A denied permission gives the right Failed reason and no player.
- `live_has_no_jobs`: Unit. `MeasureFile` in live mode does nothing.
- `app_live_real_camera`: Manual, on the dev Mac from Terminal. OPEN CAMERA shows the picture and the meters move with sound. Record the result in the commit message.
