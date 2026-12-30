# Display honours colour tags and marks every assumption

Status: accepted

## Context

The operator checks colorimetry. A player that quietly corrects, guesses or adapts the picture hides the faults that the operator is looking for. A player that shows raw values with no interpretation is hard to judge by eye.

## Decision

- AnyPlay shows the picture as the file's colour tags say.
- When a tag is not set, mpv selects a value. The COLOR tab shows the file value as NOT SET and the value used with ASSUMED.
- The display ICC profile is not applied, and there is no setting for it. The first design had one. It never gave a profile to mpv, so the owner had it removed (#199).
- HDR is tone-mapped to SDR, and the picture has an "HDR · TONE-MAPPED" badge.
- The readout is read-only in v1. A container against bitstream mismatch warning and manual override are v1.1.

## Consequences

- The COLOR tab has two columns, file and player, fed by two sources (header probe and mpv).
- With no display profile, the picture is not colour accurate on a wide-gamut display. The operator checks tags by the readout and uses the picture for gross faults.
- Camera sources nearly always show ASSUMED. That is correct and stays visible.
