# Cameras and cards

1. Press OPEN, then OPEN CAMERA, or press Cmd+Shift+O (Ctrl+Shift+O).
2. Select the DEVICE. The other rows show what it can do.
3. Press OPEN, or Enter.
4. The first time on macOS, allow the camera and the microphone.

| Row | Selects |
| --- | --- |
| DEVICE | The camera, card input or NDI source |
| SIZE | The frame size |
| FRAME RATE | The frames each second |
| COLOR | The pixel format |
| AUDIO IN | The audio input, or NO AUDIO |

A row with one value shows it as text. When a new size does not have the rate or color that you had, the row shows the nearest one and WAS with the old value. If the audio input you used last is not connected, AUDIO IN shows WAS with its name. AnyPlay uses it again when it is back.

AnyPlay remembers the mode and the audio input for each device. With no earlier choice it takes the largest 16:9 size at a video rate.

To change an open input, press DEVICE, MODE or AUDIO IN under the picture, select, and press APPLY. The input closes and opens again.

There is no timeline, range or ANALYZE for a live input. The meters, loudness and scopes work as for a file. AnyPlay does not record.

If a camera disconnects, AnyPlay does not connect to it again by itself. Open it again.

## AJA cards

The SDI and HDMI inputs of an AJA card show in DEVICE after the cameras. They cannot play yet. Install the AJA driver first. AnyPlay does not include it. When an SDI input has RP 188 timecode, the live clock uses it.

## DeckLink and NDI

DeckLink and NDI need a plugin. No plugin is available for this version, so the two rows in SETTINGS show NOT AVAILABLE.
