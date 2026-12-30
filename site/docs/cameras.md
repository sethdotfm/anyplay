# Cameras and cards

1. Press OPEN, then OPEN CAMERA, or press Cmd+Shift+O (Ctrl+Shift+O).
2. Select the DEVICE. The other rows show what it can do.
3. Press OPEN, or Enter.
4. The first time on macOS, allow the camera and the microphone.

![The CAMERA panel with a made-up device. SIZE is 3840x2160. FRAME RATE is 29.97 fps with WAS 59.94 fps under it, and COLOR has one value, as text, with WAS and the old value.](images/camera.webp)

| Row | Selects |
| --- | --- |
| DEVICE | The camera, card input or NDI source |
| SIZE | The frame size |
| FRAME RATE | The frames each second |
| COLOR | The pixel format |
| AUDIO IN | The audio input, or NO AUDIO |

A row with one value shows it as text. When a new size does not have the rate or color that you had, the row shows the nearest one and WAS with the old value. If the audio input you used last is not connected, AUDIO IN shows WAS with its name. AnyPlay uses it again when it is back.

AnyPlay remembers the mode and the audio input for each device. With no earlier choice it takes the largest 16:9 size at a video rate.

## Change an open input

Press DEVICE, MODE or AUDIO IN in the bar under the picture. The same panel opens. Select, then press APPLY. Nothing changes before you press it, because the input closes and opens again, and the integrated loudness starts again.

![A made-up camera that is open. The bar under the picture has LIVE, DEVICE, MODE and AUDIO IN, and the time since open is under it.](images/live.webp)

There is no timeline, range or ANALYZE for a live input. The meters, loudness and scopes work as for a file. AnyPlay does not record.

## Messages

| Text | Meaning |
| --- | --- |
| NO SOURCE FOUND | No device is connected |
| DEVICE LIST FAILED | AnyPlay cannot read the list of devices |
| DEVICE DISCONNECTED | The selected device went away. The panel finds it again when you connect it |
| IN USE BY ANOTHER APP | A different app uses the camera. On macOS you can try to open it |
| NOT LISTED | The device does not give its sizes |
| CARD INPUT CANNOT PLAY YET | See [AJA cards](#aja-cards) |

For the permission of the camera and the microphone, see [Troubleshooting](troubleshooting.md#the-camera-does-not-show).

If a camera disconnects, AnyPlay does not connect to it again by itself. Open it again.

## AJA cards

The SDI and HDMI inputs of an AJA card show in DEVICE after the cameras. They cannot play yet. Install the AJA driver first. AnyPlay does not include it. When an SDI input has RP 188 timecode, the live clock uses it.

## NDI

NDI needs two things on this computer: the NDI plugin of AnyPlay, and the NDI runtime, which comes with [NDI Tools](https://ndi.video/tools/). No plugin is released yet, so [INSTALL NDI PLUGIN](settings.md#install-ndi-plugin) shows NOT AVAILABLE. If you have a plugin that you or a colleague built, see [Put the NDI plugin there by hand](settings.md#put-the-ndi-plugin-there-by-hand).

With the plugin and the runtime, the NDI sources on your network show in DEVICE after the cameras and cards. Select one and press OPEN. The list updates each second while the panel is open.

- The sender sets the size and the frame rate, so there is nothing to select. AUDIO IN is the sound of the source, or NO AUDIO.
- Under the picture, AnyPlay shows NDI, the frame rate, INTERLACED if the source sends fields, and the bandwidth.
- If the source sends timecode, the live clock uses it.

**NO SIGNAL** shows over the picture when the source sends nothing. AnyPlay waits with no time limit. When the source comes back, it plays again, also with another size or rate. The [alarm list](alarms.md) keeps the start and the end of each gap.

**PLAYER DROPPED FRAMES** counts the pictures that came to this computer and that AnyPlay did not show in time. After a stop of the picture, AnyPlay leaves out what is old, picture and sound, and goes on with the newest. Pictures that were lost on the network are not in this count.

If the plugin stops, AnyPlay starts it again. If it stops three times in a row, the picture area shows the reason. Open the source again. The source list also stops after three times: close VIDEO IN and open it again.

NDI® is a registered trademark of Vizrt NDI AB.

## DeckLink

DeckLink needs a plugin. No plugin is available for this version, so the row in SETTINGS shows NOT AVAILABLE.
