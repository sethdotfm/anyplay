# Workspace panels

The design note for ticket 171 (issue #169). The operator moves, docks, floats and hides the parts of the window. SPEC.md 7.2 and 7.12 say what the build does. This note says how, and why.

## Units

A **unit** is a part of the window that the operator can move. There are 15.

| Unit | Smallest size (px) | Can hide or float |
| --- | --- | --- |
| ALARMS | 168 x 120 | No |
| PLAYBACK | 800 x 140, always the full width of the left column | No |
| METERS | 360 x 260 | Yes |
| LOUDNESS | 360 x 128 | Yes |
| FILE, VIDEO, AUDIO, COLOR, METADATA, SCOPES, CAPTIONS | 440 x 168 | Yes |
| WAVEFORM, PARADE, VECTOR, HISTOGRAM, once out of SCOPES | 360 x 174 | Yes |

`Unit::min_size` has the values, from the tokens in `theme.rs`. The picture keeps 320 x 180.

PLAYBACK is the timeline band (the input bar in live mode) and the transport band, as one unit. The operator reads the playhead and drives it in one place, so the two never part.

The picture, the top bar and the fact strip are not units. They keep their place. So the operator always has one picture, one playhead and one alarm list.

### Scopes

Each scope is a unit, but it has a place only after it leaves the SCOPES tab. A scope that the layout does not name is in the tab. So the default layout and every older file stay as they are, and SCOPES is still one tab. The other model, four units in a group inside SCOPES, would need tabs inside a tab and a new saved form for the default.

A scope that goes back gives up its place. It has no home to return to outside the tab, and HIDE is not offered: the names in the tab turn a scope off.

## Layout model

`crates/ui/src/workspace.rs` holds plain data and geometry, with no egui state.

- A **group** is one or more units in one place. Two or more units, or one readout tab, have a tab strip.
- A **dock side** is left, top, right or bottom of the picture. Left and right stack their groups. Top and bottom put them side by side.
- A unit that is not docked is **away**: hidden or floating. It keeps its home (side, group, neighbors), so it goes back to its place.
- ALARMS and PLAYBACK are alone in their group, so neither can go behind a tab.

`arrange` gives the areas. From the outside in:

1. The right column, full height.
2. PLAYBACK, as a band of its own at the full width that is left. The transport is at the window edge and the timeline is inward of it.
3. The bottom row, then the top row.
4. The left column.
5. The picture gets the rest.

The default workspace gives the regions of the window before this ticket, to the pixel.

In a side, a group has the size that the operator dragged, or a share of the spare height or width. The last group takes what is left, so there are no gaps. LOUDNESS alone in a column has one height. In a window that is too small for the layout, the units shrink and nothing goes to zero.

PLAYBACK docks at the top or the bottom only. In a column its playhead would move less than one pixel for many frames, and neither the transport row nor the live input bar fits.

The two rows change order at the top. The timeline stays next to the picture, so the hover tag, the fault box, the IN and OUT field and the CAMERA panel open over the picture at both places, and never over the transport. `shell::opens_below` picks the direction from the place of the band on screen, not from the layout, so the fullscreen band needs no rule.

## Dock targets

The operator drags a tab, or the grip of a unit with no strip. The grip is six pairs of dots at the top of METERS, LOUDNESS and ALARMS, and at the left end of the timeline band for PLAYBACK. It shows only while the pointer is over the unit. In a floating window it always shows.

| Pointer over | Result |
| --- | --- |
| The outer 25% of the picture | Docks on that side |
| The middle of the picture, or outside the window | Floats |
| The tab strip of a group | Goes into the strip at that place |
| The middle of a group | Joins the group as its last tab |
| The first or last 25% of a group | A group of its own before or after it |

While the drag runs, an outline with the name of the unit shows the exact area that it gets. It drops one frame after the release, so the main window gets its arrow cursor back before a new window can open under the pointer. If a unit would go under its smallest size, the outline is grey with NO ROOM and the drop does nothing. Escape stops the drag.

## Floating windows

- A floating unit is an OS window of the same process (ADR 0007). It is an egui immediate viewport: it draws in the frame of the main window from the same view model.
- Closing it, with its close button or Cmd+W, docks the unit again. Closing the main window closes them all.
- It has the same grip as a docked unit. A drag of the grip onto the main window docks the unit where the outline shows. A release inside the floating window docks nothing, because there the operator sees that window, not what is under it.
- Every key of the player works while a floating window has the focus. The window passes each key press to the main one. Cmd+W is the exception. While the operator types in a field, only the Cmd and Ctrl keys pass.
- If its monitor is gone for 2 s, the unit docks again. macOS reports a window on no screen. On Windows, AnyPlay asks `MonitorFromRect`.
- In fullscreen the floating windows stay. While METERS floats, the meter overlay is off.
- A floating window is a normal window. It is not always on top.

### Why a grip and not the title bar

The system moves a window by its title bar, and winit 0.30 gives only `Moved` events for that drag. macOS sends no release, and Windows does not pass one on. A dock on a title bar drag would have to guess when the operator let go, or ask each system for the mouse buttons. It would also dock a window that the operator only wanted to put over the main one. So the title bar moves, and the grip docks.

The grip drag starts in the floating window, which keeps getting the pointer until the release. `dock::translate` turns that pointer into a point of the main window from the two `inner_rect`s. On macOS all monitors share one space in points. On Windows the shared space is in pixels, so the scales of the two windows count.

## Saved form

The key `workspace` is in the section of each computer in `settings.json`, because it depends on the screens. It is null for the default layout. An older file has no such key and opens with the default layout.

```json
"workspace": {
  "left": { "size": 360, "groups": [
    { "units": ["alarms"], "size": null },
    { "units": ["meters", "loudness"], "size": 300 } ] },
  "top": { "size": null, "groups": [] },
  "right": { "size": null, "groups": [
    { "units": ["file", "video", "audio", "color", "metadata", "captions"], "size": null } ] },
  "bottom": { "size": null, "groups": [ { "units": ["timeline"], "size": null } ] },
  "away": [
    { "unit": "scopes", "state": "floating", "rect": [1500, 80, 560, 420],
      "home": { "side": "right", "group": 2, "with": ["file", "video"], "at": 5 } } ]
}
```

- PLAYBACK is saved as `timeline`, the word from when the transport was not part of it. A new word would gain nothing, and an older file or an older build keeps the place.
- `right_width` and `meter_height` keep their keys, so the sizes of an older file stay.
- The tab in front is not saved. It was not saved before.
- After a load, `normalize` puts each unit in one place. A unit that the file does not name goes to its default place, so a damaged file or an older one never loses a unit.
- Two AnyPlay windows write the same file. The last writer wins, as for the other settings.

## A layout of our own, not a dock crate

`egui_tiles` 0.19 and `egui_dock` 0.23 both support egui 0.38. AnyPlay uses neither:

- The picture is not a pane. It must stay in the center, it cannot go into a tab, and `app` paints the video on it. Both crates treat all panes alike.
- The default layout must stay the same to the pixel. The strip, the column limits and the meter height rule would need to be written again on top of the crate.
- The floating windows, the keys in them and the smallest sizes are our own work in each case.
- Our model is one file, and it adds no dependency.

## Later

- More than one timeline or alarm list: `Unit` gets a number, and only `normalize` counts them.
- Named layouts.
