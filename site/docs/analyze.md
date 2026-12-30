# Analyze

ANALYZE reads the media data, not only the header. It can take a long time for a large file or a slow share. It starts only when you press it, and you can play the file while it runs.

1. Open the FILE tab.
2. Press ANALYZE.
3. Select ANALYZE FILE, or ANALYZE RANGE to read only from IN to OUT.

CANCEL stops it. CLOSE stops it too.

## Results

| Tab | After ANALYZE |
| --- | --- |
| FILE | The bit rate graph, the lowest, mean and highest bit rate, the keyframe interval and the exact frame count |
| VIDEO | FRAMES MISSING IN FILE, the frame rate type (CFR is constant, VFR is variable), and the active picture with its black bars |
| AUDIO | The highest sample peak of each channel, and for each loudness source the integrated loudness, the loudness range and the true peak. Also graphs of the level over time |
| VIDEO, captions | The number of cues and the first and last cue of each caption track in the file |

The clips and the missing frames also show in the [alarm list](alarms.md) and on the timeline. The frame number loses its `~` mark after ANALYZE FILE.

The audio results are for the active track. ANALYZE RANGE does not change the fact strip, because the strip describes the whole file.

## Graphs

- Hold the pointer over a graph to read the values at that time.
- Turn the wheel or pinch to zoom, and drag to move. Double-click to see the whole file.
- SMOOTH makes the lines smoother: OFF, LOW (1 second) or HIGH (5 seconds). It does not change the values.

While the file plays, a graph shows 60 seconds around the play position, unless you zoomed.
