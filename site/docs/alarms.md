# Alarms

The list at the left of the picture records each caution and warning of this session. With none, it shows NO ALARM.

Press an entry to go to the time of the fault, or to the tab that has the details. An entry with a count, such as "3 TIMES, FIRST", shows the time of the first one. The timeline has a mark for each one.

RESET, beside the meters, clears the alarms that come from playback. Alarms that are facts of the file stay until the next open.

Red is a warning. Amber is a caution. Gray is information.

## Audio

| Alarm | Level | Meaning | Clears |
| --- | --- | --- | --- |
| CH n CLIP | Warning | A sample on this channel is at or above -0.1 dBFS | RESET, or a press on the channel's bar |
| TRUE PEAK | Warning | The true peak is above 0 dBTP | RESET |
| NOT IN TARGET | Caution | The integrated loudness is outside the tolerance of the [loudness target](loudness.md#loudness-target) | When the value is in the tolerance, or RESET |
| CH n NO SIGNAL | Caution | The channel stayed below -90 dBFS for 2 seconds. It shows on the meter and in the AUDIO tab only, because silence is normal in many files | When a signal comes |
| MORE THAN 32 CHANNELS | Caution | The meters show the first 32 channels only | Next open |
| NO AUDIO OUTPUT | Caution | The computer has no audio output device. The meters still work | When a device is available |

## Picture and file

| Alarm | Level | Meaning | Clears |
| --- | --- | --- | --- |
| COLOR ASSUMED | Caution | One or more color tags are not set. The COLOR tab shows the value that the player selected | Next open |
| COLOR TAG CONFLICT | Caution | The container and the bitstream have different color tags. The COLOR tab shows both values. See [Color](color.md#tags-that-disagree) | Next open |
| COLOR OVERRIDE | Caution | You put a value over a color tag, so the picture is not as the file says. See [Color](color.md#put-a-value-over-a-tag) | AUTO, the X in the fact strip, or next open |
| FRAMES MISSING IN FILE | Caution | ANALYZE found gaps in the video times: the recording has missing frames | Next open |
| DECODE ERROR | Warning | A part of the video or audio did not decode. The file can be damaged | Next open |
| ALPHA NOT DECODED | Caution | The header says that the video has alpha, but the decoder gave none. The picture shows opaque | Next open |
| PLAYER DROPPED FRAMES | Information | This computer did not show all the frames in time. It is not a fault of the file | RESET |
| STATS NOT AVAILABLE | Caution | AnyPlay could not read the header, or it took more than 5 seconds. The picture can still play | Next open |
| ANALYSIS FAILED | Warning | ANALYZE stopped with an error. The FILE tab shows the reason | Next ANALYZE |

PLAYER DROPPED FRAMES can also show TURN ON HARDWARE DECODE, or DECODE IS SLOW with the measured rate. See [Playback is not smooth](troubleshooting.md#playback-is-not-smooth).

## The source does not open

| Alarm | Level | Meaning |
| --- | --- | --- |
| CANNOT PLAY THIS FILE | Warning | AnyPlay cannot read the format or decode a track. The picture area shows the reason. AnyPlay never plays only the sound or only the picture of such a file without this alarm |
| FILE NOT FOUND | Warning | The file is not at its path |
| CANNOT READ FILE | Warning | A read failed, for example because a network share disconnected |

## Live

| Alarm | Level | Meaning |
| --- | --- | --- |
| NO SIGNAL | Warning | A network stream or an [NDI source](cameras.md#ndi) stopped. AnyPlay connects again. The entry shows the start and the end of the gap |
| CANNOT OPEN mode | Warning | The camera did not open in this mode. The audio input continues |
| CAMERA DISCONNECTED | Warning | The camera stopped. Open it again |
| NO CAMERA PERMISSION | Warning | The system does not let AnyPlay use the camera |
| NO AUDIO INPUT PERMISSION | Warning | The system does not let AnyPlay use the audio input |

## Messages in the top bar

These show for 10 seconds and are not in the list.

| Message | Meaning |
| --- | --- |
| ONE FILE ONLY | You dropped more than one file. AnyPlay opened the first |
| SETTINGS NOT SAVED | AnyPlay could not write the settings file. The drive can be full or read-only |
