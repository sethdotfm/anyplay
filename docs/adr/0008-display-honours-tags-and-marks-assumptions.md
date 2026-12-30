# Display honours colour tags and marks every assumption

Status: accepted

## Context

The operator checks colorimetry. A player that quietly corrects, guesses or adapts the picture hides the faults that the operator is looking for. A player that shows raw values with no interpretation is hard to judge by eye.

## Decision

- AnyPlay shows the picture as the file's colour tags say.
- When a tag is not set, mpv selects a value. The COLOR tab shows the file value as NOT SET and the value used with ASSUMED.
- The display ICC profile is not applied, and there is no setting for it. The first design had one. It never gave a profile to mpv, so the owner had it removed (#199).
- HDR is tone-mapped to SDR, and the picture has an "HDR · TONE-MAPPED" badge.
- A tag that the container and the bitstream state differently is a caution, with both values. The decoder decides which one the picture has, and AnyPlay does not pick a side.
- The operator can put a value over each tag, to see the picture as another player or a corrected file would show it. It is a caution while it is in use, stands next to the file value and never in its place, ends with the source, and is not saved. The file does not change.
- The override is mpv's `format` filter, first in the video chain (label `color`). It only changes how the samples are read, so the LUT, the scopes and the view aids come after it and need no rule of their own. The renderer properties (`video-params`) give the values before it, so the tab can always say what AUTO is.

## Consequences

- The COLOR tab has two columns, file and player, fed by two sources (header probe and mpv). A conflict needs a third one: a read of the first picture, because the header probe merges the two places of a tag into one value.
- With no display profile, the picture is not colour accurate on a wide-gamut display. The operator checks tags by the readout and uses the picture for gross faults.
- BT.601 primaries and the SDR curves other than BT.709 are not offered. With no display profile mpv does not convert them, so the menu would do nothing.
- A developed photo takes no override. mpv reads it one time, and its color is the develop's.
- Camera sources nearly always show ASSUMED. That is correct and stays visible.
