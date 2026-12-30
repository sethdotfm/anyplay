# Settings

Press SETTINGS in the top bar, or Cmd+, (Ctrl+, on Windows). Each change is saved at once.

## PLAYBACK

### PLAY ON OPEN

ON starts to play a file when it opens. The start value is OFF, so a file makes no sound before you press PLAY.

### SCRUB

SPEED shows keyframes while you drag on the timeline and the exact frame when you release. QUALITY shows the exact frame all the time, which can be slow for some files. The start value is SPEED.

### HARDWARE DECODE

ON uses the video decoder of the graphics hardware. It applies at the next open. It can help with large H.264 and HEVC files. The start value is OFF.

## PICTURE

### ALPHA BACKGROUND

What shows behind the transparent parts of a picture: CHECKERBOARD, BLACK, WHITE or GRAY.

### LUT

LOAD opens a `.cube` file. If the `LUTs` folder beside the settings file has `.cube` files, LOAD lists them, and OPEN FILE opens a different one. CLEAR removes the LUT. If a file is not correct, AnyPlay keeps the old LUT and shows BAD LUT FILE with the reason. The line under the name tells what the picture does with the LUT: see [color](color.md#lut).

![SETTINGS with its sections PLAYBACK and PICTURE. The LUT row shows LOGC3 and APPLIED, the four buttons of LOG TO 709 are one above the other, and the list of the "..." button is open.](images/settings.webp)

### LOG TO 709

Four buttons, one above the other, each with one LUT. They start as S-LOG3, LOGC3, V-LOG and C-LOG3. To put your own file on a button, load it, press REPLACE and select the button.

The "..." button lists the four factory LUTs. Select one to use it. REPLACE then puts it on a button, the same as a file. RESET ALL at the end of that list gives each button its first LUT again.

## AUDIO

### AUDIO OUTPUT

The device that plays the sound. SYSTEM DEVICE follows the system.

### BALLISTICS

How the meter bars move.

| Choice | Rise | Fall |
| --- | --- | --- |
| DIGITAL PEAK | At once | 20 dB in 1 second |
| VU | 99% in 300 ms | The same as the rise |
| PPM I | 10 ms integration | 20 dB in 1.5 seconds |
| PPM II | 10 ms integration | 24 dB in 2.8 seconds |

The start value is DIGITAL PEAK.

### LOUDNESS TARGET

NONE, EBU R128, ATSC A/85, STREAMING -14 LUFS, STREAMING -16 LUFS or CUSTOM. CUSTOM adds three rows: INTEGRATED, TOLERANCE and TRUE PEAK LIMIT. See [Loudness](loudness.md#loudness-target).

## CAPTIONS

The look of text captions.

### POSITION

FILE keeps the positions in the file. BOTTOM and TOP put every text caption there.

### SIZE

S, M, L or XL. The start value is M.

### TEXT

WHITE, YELLOW, or HEX with your own color as `#RRGGBB`. Press the color square to select the color in the color picker of the system.

### BOX

The box behind the text, OFF or ON, with its opacity from 0% to 100%. It starts ON at 75%.

### OUTLINE

A line around the letters, OFF or ON. It starts ON.

## WORKSPACE

One row for METERS, LOUDNESS and each tab. A scope that left the SCOPES tab also has a row, with DOCK and FLOAT:

| Choice | Effect |
| --- | --- |
| DOCK | The panel is in the main window, at its last place |
| FLOAT | The panel is in its own window |
| HIDE | The panel does not show |

RESTORE DEFAULTS puts all panels back where they started. See [Move the panels](index.md#move-the-panels).

## APPLICATION

### THEME

SYSTEM, DARK or LIGHT. SYSTEM follows the computer. The area around the picture stays dark in all three.

### HELP

OPEN HELP opens this documentation in your browser, from the copy in the app. It needs no network. F1 does the same.

## PLUGINS

### INSTALL DECKLINK PLUGIN

For DeckLink input and output. No plugin is available for this version, so the row shows NOT AVAILABLE.

### INSTALL NDI PLUGIN

For NDI input. No plugin is released yet, so the row shows NOT AVAILABLE and AnyPlay cannot install one. See [NDI](cameras.md#ndi) for how a source plays.

The row also says when the NDI runtime is not installed. AnyPlay does not include it: install [NDI Tools](https://ndi.video/tools/).

#### Put the NDI plugin there by hand

If you have a built plugin, put it in this folder with this name:

| System | Folder | File name |
| --- | --- | --- |
| macOS | `~/Library/Application Support/AnyPlay/plugins/ndi` | `anyplay-ndi-macos-aarch64` |
| Windows | `%LOCALAPPDATA%\AnyPlay\plugins\ndi` | `anyplay-ndi-windows-x64.exe` |

The row then shows INSTALLED. AnyPlay never removes or replaces a plugin that it did not install, so the switch does not work for it. To remove it, close AnyPlay and delete the file.

### OUTPUT

The DeckLink output for playback. It shows only when the DeckLink plugin is installed.

## PORTABLE SETTINGS

MAKE PORTABLE puts the settings in a folder beside the app. See [Portable folder](portable.md).

## Version

The last line of the panel is the version and the build. Give it when you report a problem.

## Settings outside the panel

### SMOOTH

Above the graphs of [Analyze](analyze.md#graphs): OFF, LOW or HIGH. The start value is LOW.

### ALPHA VIEW

In the top bar for a file with alpha: FILL, KEY or SPLIT. See [Picture](picture.md#alpha).

### FALSE COLOR and PEAKING

In the SCOPES tab, or the keys E and P. AnyPlay does not save them: both are off in a new window. See [Picture](picture.md#false-color-and-peaking).

### Column sizes

AnyPlay saves the width of the right column and the height of the meters.

## The settings file

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/AnyPlay` |
| Windows | `%APPDATA%\AnyPlay` |

The file is `settings.json`. To go back to the start values, close all AnyPlay windows and delete it. Put `.cube` files in a folder named `LUTs` beside it.
