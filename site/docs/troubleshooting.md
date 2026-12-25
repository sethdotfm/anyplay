# Troubleshooting

## The app does not open

**macOS says that it cannot check the app, or that the app is damaged.** Clear the quarantine flag. See [Install](install.md#macos).

**Windows: THIS PC HAS NO OPENGL 2 DRIVER.** Install the driver from the maker of the graphics card. A remote session or a virtual machine can have no such driver.

**Windows: FILE NOT FOUND or FILE ERROR, with COPY THE WHOLE ANYPLAY FOLDER AGAIN.** A file is missing from the AnyPlay folder. Unzip the package again and keep its files together.

## CANNOT PLAY THIS FILE

The picture area shows the reason.

| Reason | What to do |
| --- | --- |
| No decoder for a codec | AnyPlay cannot decode this codec. Make the file again in a different codec |
| The decoder failed | The file is damaged, or AnyPlay cannot read this kind of the format. Try the file in the app that made it |
| No picture after 20 seconds | Try the file in the app that made it |
| Unrecognized file format | It is not a video, audio or photo file that AnyPlay knows |

The tabs still show the header if AnyPlay could read it.

## Playback is not smooth

PLAYER DROPPED FRAMES means that this computer was too slow. The file is not at fault.

- Set [HARDWARE DECODE](settings.md#hardware-decode) to ON and open the file again. It does not help with NotchLC or with a file that has alpha.
- Copy the file from the network share to a local drive.
- Wait for ANALYZE to finish, or cancel it.

For an NDI source HARDWARE DECODE does not help. Close other apps, or select a smaller size at the sender.

FRAMES MISSING IN FILE is different: the file itself has gaps.

## No sound

- Look at the meters. If they move, the sound is in the file. Look at the volume fader, MUTE, SOLO and MONITOR, and at [AUDIO OUTPUT](settings.md#audio-output).
- If the meters do not move, press T to try the next audio track.
- There is no sound above 2x speed or during backward play.
- NO AUDIO means that the file has no audio track.

## The camera does not show

- **NO CAMERA PERMISSION.** On macOS, open System Settings, then Privacy and Security, then Camera, and turn on AnyPlay. On Windows, open Settings, then Privacy and security, then Camera. NO AUDIO INPUT PERMISSION is the same, for Microphone.
- **CANNOT OPEN and a mode.** Select a different SIZE, FRAME RATE or COLOR in the [CAMERA panel](cameras.md).
- **NO SOURCE FOUND.** Connect the camera. The list reads the devices again every 2 seconds.
- **CAMERA DISCONNECTED.** Connect the camera, close other apps that use it, and open it again.

## The LUT does not show

The line under the name of the LUT in SETTINGS, and in the COLOR tab, tells why.

- **NOT AVAILABLE. NO PICTURE.** The file has only sound.
- **FAULT.** The LUT did not run on this computer. The line has the reason, and the picture shows without the LUT.
- **BAD LUT FILE.** The `.cube` file is not correct. AnyPlay keeps the LUT that you had.

## A panel is not in sight

In SETTINGS, under [WORKSPACE](settings.md#workspace), press DOCK for that panel, or RESTORE DEFAULTS for all of them.

## A stream does not connect

- **NEXT TRY IN.** Make sure that the host, the port and the passphrase are correct, and that a firewall does not block the port.
- **WAITING FOR SENDER.** AnyPlay listens. The sender must call this computer, on the port in the URL.
- **LOSS.** The network loses data. Set a higher LATENCY.

## Settings do not stay

SETTINGS NOT SAVED means that AnyPlay cannot write its settings file. Make sure that the drive is not full or read-only. If you use a [portable folder](portable.md), use a new enough version on each computer.

## Report a problem

Open an issue at [github.com/sethdotfm/anyplay](https://github.com/sethdotfm/anyplay/issues). The repository is public, so do not include client names, media or passwords. Give the last line of SETTINGS, which is the version and the build.

If AnyPlay stopped by itself, look for a crash log:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Logs/AnyPlay` |
| Windows | `%LOCALAPPDATA%\AnyPlay\crash` |

A crash log can have the name of the open file. Read it before you share it.
