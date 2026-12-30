# Timeline and range

## Scrub

Press or drag on the timeline to move through the file. When you release, the picture is the exact frame. The [SCRUB](settings.md#scrub) setting selects how the picture follows the drag.

Hold the pointer over the timeline to see the timecode at that point. The right end shows the duration and, under it, the time that is left.

## IN and OUT

The range is the part of the file from IN to OUT.

- Press I to set IN at the current frame, and O to set OUT.
- Drag the IN or OUT cap above the track.
- Press a cap to type a timecode. You can type `HH:MM:SS:FF`, `MM:SS:FF`, `SS:FF`, or a number of frames from the start as `+100` or `100f`.

To remove one point, press the X beside its cap. Option+I or Option+O (Alt+I or Alt+O on Windows) does the same. X on the keyboard removes both points.

AnyPlay does not save the range or write it to the file. The range ends when the file closes.

If a typed timecode cannot be used, the field shows the reason:

| Text | Meaning |
| --- | --- |
| NOT A TIMECODE | The text is not a timecode, or drop-frame skips that number |
| BEFORE FILE, PAST END | The time is not in the file |
| AFTER OUT | IN is at or after OUT |
| BEFORE IN | OUT is at or before IN |

## Loop

A new range turns LOOP on, and play goes from OUT back to IN. Press LOOP or Shift+L to turn it off and on. With no range, LOOP repeats the whole file.

With a range, INTEGRATED and TRUE PEAK count only the audio from IN to OUT. ANALYZE RANGE reads only the range. See [Loudness](loudness.md) and [Analyze](analyze.md).

## Marks

A mark on the top edge of the track shows where a fault happened. Red is a warning and amber is a caution. Hold the pointer over a mark to see what it is. Press it to go there. See [Alarms](alarms.md).
