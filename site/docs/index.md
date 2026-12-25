# AnyPlay

AnyPlay is a desktop player for checking recorded media. Open a file, a camera or a network stream. AnyPlay shows the picture, the audio meters, the bit rate, the color tags and the metadata. It shows values, and you decide if they are correct.

AnyPlay is for macOS on Apple Silicon and Windows x64.

## Check a file

1. Press OPEN FILE and select a file, or drop a file on the window. The file opens stopped on its first frame.
2. Read the strip under the top bar. It shows the codec, frame size, frame rate, scan, color, audio, duration and bit rate from the file header. See [Facts and tabs](facts.md).
3. Look at the column at the left of the picture. It shows NO ALARM, or one entry for each caution and warning. See [Alarms](alarms.md).
4. Press Space to play. Look at the [meters](meters.md) and listen.
5. For values that need the whole file, such as the integrated loudness or missing frames, press ANALYZE in the FILE tab. See [Analyze](analyze.md).
6. Press CLOSE. AnyPlay stops its helper programs and releases the file.

## The window

| Part | What it has |
| --- | --- |
| Top bar | OPEN, CLOSE, the file name, a summary, SETTINGS and the fullscreen button. The caption selector and ALPHA VIEW show only for a file that has captions or alpha |
| Fact strip | Eight facts from the file header |
| Alarm list | The cautions and warnings of this session, at the left of the picture |
| Picture | The video in its correct shape |
| Timeline | The scrub bar with the IN and OUT points. For a camera or a stream, the live input bar |
| Transport | The play buttons, the timecode and SPEED |
| Right column | The meters, the loudness and the tabs |

Drag the left edge of the right column to change its width. Drag the line under the meters to change their height. Double-click either one to go back to the default.

## Move the panels

Point at the top of a panel to show its grip, then drag the grip. You can also drag a tab. A blue preview shows where the panel goes:

- On an edge of the picture: the left, top, right or bottom.
- Between two panels.
- On a row of tabs: the panel becomes a tab there.
- On the middle of the picture: the panel opens in its own window.

To dock a panel from its own window, drag its grip onto the main window. Close the window to put the panel back where it was. The title bar only moves the window.

PLAYBACK is the timeline and the buttons under it, with the timecode and the speed. One grip, at the left end of the timeline, moves all of it. At the top, the buttons are over the timeline, so the timeline stays next to the picture.

NO ROOM means that the picture would become too small. PLAYBACK and the alarms can move, but they always show in the main window. PLAYBACK goes to the top or the bottom only. AnyPlay saves the layout. To hide a panel, or to go back to the start, see [WORKSPACE](settings.md#workspace).

## Colors

The normal state is gray. Amber is a caution and red is a warning, and each one also has a text label. Cyan shows the item that you selected to act on, such as a range.

## What AnyPlay reads

When a file opens, AnyPlay reads only its header. It reads the whole file only when you ask, with ANALYZE or with the CAPTIONS tab. AnyPlay does not write to your media files.
