# Cameras and cards

1. Press OPEN, then OPEN CAMERA, or press Cmd+Shift+O (Ctrl+Shift+O).
2. The first time on macOS, allow the camera and the microphone.
3. Select the input in the live input bar, under the picture.

| Selector | Selects |
| --- | --- |
| VIDEO IN | The camera or card input |
| MODE | The frame size and frame rate |
| AUDIO IN | The audio input, or NO AUDIO |

AnyPlay remembers the mode and the audio input for each camera.

There is no timeline, range or ANALYZE for a live input. The meters, loudness and scopes work as for a file. AnyPlay does not record.

If a camera disconnects, AnyPlay does not connect to it again by itself. Open it again.

## AJA cards

The SDI and HDMI inputs of an AJA card show in VIDEO IN after the cameras. Install the AJA driver first. AnyPlay does not include it. When an SDI input has RP 188 timecode, the live clock uses it.

## DeckLink and NDI

DeckLink and NDI need a plugin. No plugin is available for this version, so the two rows in SETTINGS show NOT AVAILABLE.
