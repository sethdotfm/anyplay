# Meters

AnyPlay numbers the channels from 1 and shows up to 32. The meters read the audio that plays, before SOLO, MUTE, MONITOR and the volume, so those do not change them.

## Read a bar

| Part | Shows |
| --- | --- |
| Outer bar | Sample peak, in dBFS |
| Inner bar | RMS over 300 ms |
| Line | Peak hold, for 2 seconds |
| Number | The highest sample peak since the last RESET |
| Clip light | A sample was at or above -0.1 dBFS |

The scale goes from 0 to -60 dBFS. [BALLISTICS](settings.md#ballistics) changes how the bar moves. It does not change the number, the hold or the clip light.

A channel below -90 dBFS for 2 seconds has an amber number. That is NO SIGNAL.

## Select the audio track

With two or more audio tracks, one track plays and the meters show that track. If all the tracks are mono, AnyPlay starts with ALL TRACKS. If not, it starts with the track that the file marks as default, or with the first.

Press T for the next track, or use AUDIO TRACK in the AUDIO tab. You cannot change the track while ANALYZE runs.

## Select what you hear

| Button | Action |
| --- | --- |
| SOLO | Hear only this channel, on both outputs. You can solo more than one |
| MUTE | Remove this channel from what you hear |
| MONITOR | Select the output: L, R, M (both), or blank (none) |

Option+1 to Option+0 (Alt on Windows) solo channels 1 to 10. At open you hear channel 1 at the left and channel 2 at the right. One channel alone plays on both.

## Volume

The fader above the meters sets what you hear, from OFF to 0 dB. It starts at 0 dB each time. Double-click it to go back to 0 dB.

## RESET

RESET clears the highest peaks, the clip lights, the audio alarms and the integrated loudness. It also sets SOLO, MUTE and MONITOR back to the state at open.

To clear one clip light, press the bar of that channel. Hold Shift and press to clear all of them.
