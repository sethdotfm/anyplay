# 054 Manual verification checklist

## Goal

Write the checklist for what no automated test covers: the packaged Mac app, and everything on a real Windows PC.

## Owns

- `docs/VERIFICATION.md`

## Depends on

051, 052

## Parallel with

053.

## Acceptance tests

- `checklist_macos_packaged`: Steps and a result table for: unzip, clear the quarantine flag, open from Finder, camera and microphone prompts show the plist text, camera picture, paired audio input, drop on both zones, new window keeps camera permission, SMB open-to-first-frame with a stopwatch on a large file, close then eject the share.
- `checklist_windows`: Steps and a result table for: unzip, SmartScreen, window appears, picture in the GL context, every transport key, meters with sound on a real output device, drop on both zones, a UVC camera with a paired audio input, device unplug, close then delete the file, Task Manager shows no `ffprobe` or `ffmpeg` after close.
- `checklist_states_unverified`: The first paragraph says that until a named person signs the Windows table, the Windows GUI is unverified.
- `checklist_ste_review`: A table for the STE review of `approved_words.txt` with a signature line.

## Notes

- This ticket is done when the document exists. The verification itself is done when the tables are filled.
