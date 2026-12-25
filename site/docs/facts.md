# Facts and tabs

## Fact strip

The strip under the top bar shows what the file header says. Press a fact to open the tab that has more.

| Fact | Tags |
| --- | --- |
| CODEC | ALPHA: the video has alpha. CC and a number: the file has caption tracks |
| FRAME SIZE | The shape, such as 16:9. CONFLICT: the header gives two shapes that differ |
| FRAME RATE | VFR LIKELY: two header rates differ. VFR: ANALYZE found a variable rate. SLOW: this computer does not play the file at its full rate |
| SCAN | PROGRESSIVE, or INTERLACED with TFF (top field first) or BFF (bottom field first) |
| COLOR | ASSUMED: a color tag is not set. CONFLICT: the container and the bitstream have different tags. OVERRIDE: you put a value over a tag, and the X sets AUTO. HDR and TONE-MAPPED: see [Color](color.md) |
| AUDIO | The number of tracks, when there are two or more |
| DURATION | |
| BIT RATE | LOSS: a stream lost data in the last 10 seconds |

During play, FRAME RATE also shows the measured rate. An amber `--` means that the header does not give the value.

## Tabs

| Tab | Shows |
| --- | --- |
| FILE | The container, size, duration, start timecode, reel name and encoder. ANALYZE is at the top |
| VIDEO | Each video track: codec, profile, frame size, pixel shape, frame rate, scan, bit rate and pixel format. Also decode, missing frames, dropped frames and caption tracks |
| AUDIO | The active track, and each audio track: title, language, codec, sample rate, bit depth and layout |
| COLOR | The color tags in the file, the values in use, and a menu to put a value over each tag |
| METADATA | Every tag in the header |
| SCOPES | [Waveform, parade, vectorscope and histogram](scopes.md) |
| CAPTIONS | [The list of captions](captions.md) |

A camera has no FILE tab, so the VIDEO tab shows. A stream has its connection in the FILE tab.

## Words in place of a value

| Word | Meaning |
| --- | --- |
| NOT SET | The file has no value for this color tag |
| NOT IN HEADER | The header does not give the value |
| NOT ANALYZED | The value needs ANALYZE FILE |
| ANALYZED | The value comes from ANALYZE |
| ASSUMED | The file has no value, and the player selected this one |
| UNDEFINED | The track has no language |
| UNKNOWN CODE | The language code is not in the ISO 639 list |
| NOT SUPPORTED | AnyPlay cannot decode the caption track |

## CHECK

The VIDEO tab shows a CHECK row when the file does not agree with itself. ASPECT CONFLICT means that the display aspect in the header and the frame size with its pixel shape differ by more than 1%.

## Find a tag

In METADATA, type in FIND. The letters must be in the tag in order, but other letters can be between them: `mdsp` finds `mastering_display`. Press a value to copy it. COPY AS JSON copies the full header as JSON.
