# Loudness

Four values show under the meters, measured to EBU R 128.

| Value | Measures | Unit |
| --- | --- | --- |
| MOMENTARY | The last 0.4 seconds | LUFS |
| SHORT-TERM | The last 3 seconds | LUFS |
| INTEGRATED | From the last seek, open or RESET to now, with silence left out | LUFS |
| TRUE PEAK | The highest true peak in the same time | dBTP |

The line above them gives the time that INTEGRATED starts from. With a range, it counts from IN to OUT, and starts again at each pass.

INTEGRATED is for the part that you played. For the value of the whole file, use [ANALYZE FILE](analyze.md).

## Source

The first line names what is measured. If the two channels that you hear are in one stereo or surround track, the source is that whole track. In all other cases the source is the pair of channels that you hear.

## Loudness target

Select a target with [LOUDNESS TARGET](settings.md#loudness-target) in SETTINGS.

| Target | INTEGRATED | TOLERANCE | TRUE PEAK LIMIT |
| --- | --- | --- | --- |
| EBU R128 | -23 LUFS | 1 LU | -1 dBTP |
| ATSC A/85 | -24 LUFS | 2 LU | -2 dBTP |
| STREAMING -14 LUFS | -14 LUFS | 1 LU | -1 dBTP |
| STREAMING -16 LUFS | -16 LUFS | 1 LU | -1 dBTP |
| CUSTOM | You set it | You set it | You set it |

With a target, the meters have a line for the target and a line for the limit. NOT IN TARGET shows when INTEGRATED is outside the tolerance. PEAK ABOVE LIMIT shows when the true peak is above the limit. The start is NONE, with no target.
