# AnyPlay

AnyPlay is a desktop player for checking recorded media. Open a file, a camera or a network stream. AnyPlay shows the picture, the audio meters, the bit rate, the color tags and the metadata. It shows values, and you decide if they are correct.

AnyPlay is for macOS on Apple Silicon and Windows x64. Linux x64 is [experimental](install.md#linux).

![The AnyPlay window with a file open: the top bar, the fact strip, the alarm list, color bars in the picture, the timeline and the buttons under it, and at the right the meters, the loudness and the tabs.](images/window.webp)

## Check a file

1. Press OPEN FILE and select a file, or drop a file on the window. The file opens stopped on its first frame.
2. Read the strip under the top bar. It shows the codec, frame size, frame rate, scan, color, audio, duration and bit rate from the file header. See [Facts and tabs](facts.md).
3. Look at the column at the left of the picture. It shows NO ALARM, or one entry for each caution and warning. See [Alarms](alarms.md).
4. Press Space to play. Look at the [meters](meters.md) and listen.
5. For values that need the whole file, such as the integrated loudness or missing frames, press ANALYZE in the FILE tab. See [Analyze](analyze.md).
6. Press CLOSE. AnyPlay stops its helper programs and releases the file.

[Verify a file from start to end](verify.md) has each step of a full check.

## The window

| Part | What it has |
| --- | --- |
| Top bar | OPEN, CLOSE, the file name, a summary, SETTINGS and the fullscreen button. The caption selector and ALPHA VIEW show only for a file that has captions or alpha |
| Fact strip | Eight facts from the file header |
| Alarm list | The cautions and warnings of this session, at the left of the picture |
| Picture | The video in its correct shape |
| PLAYBACK | The timeline with the IN and OUT points, and under it the play buttons, SPEED and the timecode. For a camera or a stream, the live input bar is in the place of the timeline |
| Right column | The meters, the loudness and the tabs |

Drag the left edge of the right column to change its width. Drag the line under the meters to change their height. Double-click either one to go back to the default.

## Move the panels

Point at a panel to show its grip, a set of dots at the top, then drag the dots. You can also drag a tab. An outline shows where the panel goes:

- On an edge of the picture: the left, top, right or bottom.
- Between two panels.
- On a row of tabs: the panel becomes a tab there.
- On the middle of the picture, or outside the window: the panel opens in its own window.

Press Escape to stop the drag.

![The dots of the meters are dragged to the left edge of the picture. An outline with the name METERS covers the lower left part of the window.](images/panel-drag.webp)

A window of a panel always shows the dots. To dock the panel, drag the dots onto the main window. Close the window to put the panel back where it was. The title bar only moves the window.

PLAYBACK moves as one panel. Its dots are at the left end of the timeline. At the top, the buttons are over the timeline, so the timeline stays next to the picture.

NO ROOM means that the picture would become too small. PLAYBACK and the alarms can move, but they always show in the main window. PLAYBACK goes to the top or the bottom only. AnyPlay saves the layout. To hide a panel, or to go back to the start, see [WORKSPACE](settings.md#workspace).

## Colors

The normal state is gray. Amber is a caution and red is a warning, and each one also has a text label. Cyan shows the item that you selected to act on, such as a range.

## What AnyPlay reads

When a file opens, AnyPlay reads only its header. It reads the whole file only when you ask, with ANALYZE or with the CAPTIONS tab. AnyPlay does not write to your media files.
