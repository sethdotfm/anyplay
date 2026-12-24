# Portable folder

AnyPlay can keep its settings and LUTs in a folder beside the app, for example on a USB drive. Each Mac and PC that uses the drive then has the same settings.

1. Copy AnyPlay to the drive and start it from there.
2. Open SETTINGS and press MAKE PORTABLE.

AnyPlay copies your settings and LUT files to a folder named `AnyPlay Data`, and uses that folder. The row shows ON and the path. You can also make the folder yourself, beside the app or one folder up.

To stop, close AnyPlay and remove the folder. AnyPlay then uses the settings on the computer.

## One drive for Mac and Windows

Format the drive as exFAT, because macOS cannot write to NTFS. Use this layout:

```
AnyPlay Data/
AnyPlay.app
AnyPlay-<version>-windows-x64/AnyPlay.exe
```

Use version 0.2.0-rc.3 or later for each copy on the drive. An older version removes the settings that it does not know.

On macOS, clear the quarantine flag first (see [Install](install.md#macos)). If you do not, macOS runs the app from a hidden copy, and the app does not find the folder.

## What goes with the folder

| With the folder | With each computer |
| --- | --- |
| Play on open, color correction, alpha background and view, scrub, smoothing, ballistics, theme, captions, loudness target, recent streams, LUT files and LOG TO 709 buttons | Hardware decode, audio output, plugins, column sizes, cameras, recent files |
