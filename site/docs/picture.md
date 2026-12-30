# Picture

AnyPlay shows the picture in the shape that the file gives. It never stretches it. Pixels that are not square show correctly.

## Zoom

- Turn the wheel or pinch to zoom around the pointer, up to 16x.
- Drag to move the zoomed picture.
- Double-click, or press Shift+0, to fit the picture again.

The small map in the left column shows which part of the picture you see. Press or drag on it to move.

## Fullscreen

Press F or F11, or the button at the right end of the top bar. On macOS, Cmd+Ctrl+F also works. Press Escape to leave.

The transport hides 2 seconds after the pointer stops. PIN keeps it in view. M shows or hides the meters over the picture, and S shows or hides the scopes. Drag either one by its top edge, and drag the grip at its bottom to change its size.

## Safe frames

G shows or hides two frames: ACTION SAFE at 90% and TITLE SAFE at 80% of the picture width and height.

## Alpha

A file with alpha has the tag ALPHA in the fact strip and the ALPHA VIEW switch in the top bar. A goes to the next view.

| View | Shows |
| --- | --- |
| FILL | The picture over the background that [ALPHA BACKGROUND](settings.md#alpha-background) selects |
| KEY | The alpha as gray: white is opaque and black is transparent |
| SPLIT | Fill at the left, key at the right |

A file with alpha always decodes in software.

## False color and peaking

E shows or hides FALSE COLOR, and P shows or hides PEAKING. Their buttons are also in the SCOPES tab. Both change only the picture that you see: the meters, the scopes and the file do not change. Both are off when AnyPlay opens a window.

FALSE COLOR shows the picture in gray and paints six bands of level. The names and the IRE values show at the top of the picture: CRUSHED 0 to 2.5, NEAR BLACK 2.5 to 10, MID GRAY 38 to 44, SKIN 52 to 60, NEAR CLIPPED 90 to 99 and CLIPPED from 99. The levels are those of the picture with the LUT, and agree with the waveform. For a log picture, load its LUT first.

![False color: the picture is gray, a green band shows MID GRAY and a pink area on a ball shows SKIN. The names and the IRE values are at the top.](images/false-color.webp)

PEAKING marks the edges that are sharp. In the SCOPES tab, select the color: RED, GREEN, BLUE or YELLOW, and how much it marks: LOW, MID or HIGH. HIGH marks more. It starts with RED and MID. When a large picture shows small, zoom in to check fine focus.

![Peaking: a red line marks the edge of a ball. The SCOPES tab shows RED and MID selected.](images/peaking.webp)
