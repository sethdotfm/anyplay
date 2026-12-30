# Captions

A file that has captions opens with them on. C shows or hides them. Shift+C goes to the next caption track, and after the last track to OFF.

The caption selector in the top bar lists the tracks and OPEN CAPTION FILE.

## Where captions come from

| Kind | Notes |
| --- | --- |
| CEA-608 and CEA-708 in the video | The track shows after the first frames play, because the header does not list it |
| Text tracks in the file | MOV text, SRT, ASS, WebVTT |
| Bitmap tracks in the file | DVD, PGS, DVB |
| A file beside the media file | The same name, with `.srt`, `.vtt`, `.ass` or `.scc`. It opens with the media file |
| OPEN CAPTION FILE | Any caption file that you select |

## Style

The CAPTIONS part of [SETTINGS](settings.md#captions) sets the position, size, color, box and outline. ASS captions keep their own style, unless you set POSITION to BOTTOM or TOP. Bitmap captions are images, so the text settings do not change them.

## The CAPTIONS tab

The tab lists the cues of the selected track. Press a cue to go to its first frame. The list follows the playback. If you scroll it, it stops, and it follows again when you play or press a cue.

For a track in the media file, AnyPlay must read the whole file to make the list. It starts when you open the tab, or when you press READ CAPTIONS.

| Text | Meaning |
| --- | --- |
| NO CAPTIONS | The file has no caption track |
| BITMAP CAPTIONS HAVE NO TEXT | The captions are images |
| NO LIST FOR EMBEDDED CAPTIONS | AnyPlay knows CEA-608 and 708 captions only as they play |
| NO CUES | The track is empty |
| CANNOT READ CAPTIONS | The read failed. The reason is under the text |
| NO CAPTIONS IN LIVE MODE | A camera or stream has no caption list |
