---
name: AnyPlay
description: Media verification player. Quiet when normal, loud when not.
colors:
  window: "#121212"
  panel: "#1a1a1a"
  control: "#262626"
  control-hover: "#303030"
  divider: "#2e2e2e"
  text-primary: "#d6d6d6"
  text-secondary: "#9a9a9a"
  text-disabled: "#6b6b6b"
  video-surround: "#000000"
  select-cyan: "#4cc2d9"
  caution-amber: "#e8a33a"
  warning-red: "#ef5350"
  on-caution: "#1a1205"
  on-warning: "#1c0505"
  on-select: "#06181c"
  meter-track: "#1f1f1f"
  meter-peak: "#6e6e6e"
  meter-rms: "#a8a8a8"
  meter-hold: "#d6d6d6"
  alpha-black: "#000000"
  alpha-white: "#ffffff"
  alpha-gray: "#808080"
  alpha-tile-light: "#8c8c8c"
  alpha-tile-dark: "#595959"
typography:
  timecode:
    fontFamily: "Atkinson Hyperlegible Mono"
    fontSize: "28px"
    fontWeight: 600
    letterSpacing: "0.02em"
  readout:
    fontFamily: "Atkinson Hyperlegible Mono"
    fontSize: "20px"
    fontWeight: 400
  button:
    fontFamily: "Atkinson Hyperlegible Next"
    fontSize: "16px"
    fontWeight: 600
    letterSpacing: "0.02em"
  body:
    fontFamily: "Atkinson Hyperlegible Next"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.4
  data:
    fontFamily: "Atkinson Hyperlegible Mono"
    fontSize: "14px"
    fontWeight: 400
  label:
    fontFamily: "Atkinson Hyperlegible Next"
    fontSize: "12px"
    fontWeight: 600
    letterSpacing: "0.06em"
  meter-scale:
    fontFamily: "Atkinson Hyperlegible Mono"
    fontSize: "11px"
    fontWeight: 400
rounded:
  sm: "2px"
  md: "4px"
  zone: "8px"
spacing:
  s1: "4px"
  s2: "8px"
  s3: "12px"
  s4: "16px"
  s5: "24px"
components:
  button:
    backgroundColor: "{colors.control}"
    textColor: "{colors.text-primary}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    height: "48px"
    padding: "0 16px"
  button-hover:
    backgroundColor: "{colors.control-hover}"
  button-selected:
    backgroundColor: "{colors.control}"
    textColor: "{colors.select-cyan}"
  button-transport:
    backgroundColor: "{colors.control}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.md}"
    height: "64px"
    width: "72px"
  button-transport-play:
    height: "64px"
    width: "112px"
  button-speed:
    backgroundColor: "{colors.control}"
    textColor: "{colors.text-primary}"
    typography: "{typography.readout}"
    rounded: "{rounded.md}"
    height: "64px"
    width: "64px"
  button-compact:
    height: "40px"
    padding: "0 12px"
  button-audio-output:
    height: "40px"
    width: "200px"
  annunciator-off:
    backgroundColor: "{colors.window}"
    textColor: "{colors.text-disabled}"
    rounded: "{rounded.md}"
    height: "40px"
  annunciator:
    backgroundColor: "{colors.control}"
    textColor: "{colors.text-primary}"
    rounded: "{rounded.md}"
    height: "40px"
  alarm-bar-caution:
    backgroundColor: "{colors.caution-amber}"
    width: "4px"
  alarm-bar-warning:
    backgroundColor: "{colors.warning-red}"
    width: "4px"
  alarm-sidebar:
    backgroundColor: "{colors.panel}"
    width: "168px"
    padding: "8px"
  timeline:
    backgroundColor: "{colors.control}"
    rounded: "{rounded.md}"
    height: "40px"
  timeline-playhead:
    backgroundColor: "{colors.text-primary}"
    width: "2px"
  timeline-tag:
    backgroundColor: "{colors.text-primary}"
    textColor: "{colors.window}"
    typography: "{typography.meter-scale}"
    rounded: "{rounded.sm}"
    height: "16px"
    padding: "0 4px"
  timeline-hover:
    backgroundColor: "{colors.text-secondary}"
    width: "1px"
  timeline-hover-tag:
    backgroundColor: "{colors.window}"
    textColor: "{colors.text-primary}"
    typography: "{typography.meter-scale}"
    rounded: "{rounded.sm}"
    height: "16px"
    padding: "0 4px"
  timeline-tick:
    backgroundColor: "{colors.text-secondary}"
    height: "6px"
    width: "1px"
  timeline-tick-minor:
    backgroundColor: "{colors.text-disabled}"
    height: "3px"
    width: "1px"
  readout-cell:
    backgroundColor: "{colors.window}"
    rounded: "{rounded.md}"
    padding: "8px"
  menu:
    backgroundColor: "{colors.panel}"
    rounded: "{rounded.md}"
    padding: "8px"
    maxWidth: "480px"
    margin: "8px"
  scroll-bar:
    backgroundColor: "{colors.window}"
    rounded: "{rounded.sm}"
    width: "8px"
  scroll-bar-handle:
    backgroundColor: "{colors.text-secondary}"
    rounded: "{rounded.sm}"
  scroll-bar-handle-hover:
    backgroundColor: "{colors.text-primary}"
  channel-label-solo:
    backgroundColor: "{colors.select-cyan}"
    textColor: "{colors.on-select}"
    rounded: "{rounded.sm}"
  right-column:
    width: "560px"
  right-column-min:
    width: "400px"
  left-column-min:
    width: "800px"
  column-handle:
    width: "8px"
  column-handle-hover:
    backgroundColor: "{colors.text-secondary}"
  meter-bar-min:
    height: "120px"
  button-alpha-view:
    height: "40px"
    width: "152px"
  alpha-tile:
    backgroundColor: "{colors.alpha-tile-light}"
    height: "16px"
    width: "16px"
---

# Design System: AnyPlay

Target design: `docs/design/ux-revision.md` (revision 2, adopted 2026-12-15) with its render `docs/design/mock-revised.html`. Styling follows Belay Lab UI (revision section H). Ticket 090 swaps the tokens first, then tickets 075 to 089 build the rest and move each part into this file, with its tokens, as they land. Until a part lands, this file describes the build and the revision describes the target.

Reference render of the build: `docs/design/mock.html` (serve `docs/design/` over HTTP; states `#main`, `#normal`, `#empty`, `#drop`, `#live`, `#speed`, `#alpha`, `#options`). All values in it are synthetic. Egui code keeps these tokens in `crates/ui/src/theme.rs`; that file and this one change together.

## Overview

**Creative North Star: "The dark cockpit"**

AnyPlay follows the dark cockpit rule from aircraft flight decks: when every system is normal, the panel is dark and quiet; a light comes on only when the operator must act or know. The window is neutral grey with no hue, so it never biases the colour judgement the operator makes on the video next to it. Colour is a state vocabulary, never decoration.

The density is that of a measuring instrument: many labelled numbers, each with a unit, set in a hyperlegible face with tabular figures. Controls are large because the operator uses them during playback without looking for them. Wording follows ASD-STE100: short words, one meaning per word, approved verbs.

The rejected look: the consumer media player with full-bleed video, floating translucent controls and stats hidden in a drawer.

**Key characteristics:**
- Chroma-free greys for all chrome.
- Three state colours: cyan (operator selection), amber (caution), red (warning).
- Every number in a mono face with a unit.
- No shadows, no gradients, no blur, no animation except state change.
- Minimum control height 40px; transport controls 64px.

## Colors

Restrained, by function: neutrals carry the whole window, three state colours carry meaning only.

### State
- **Selection cyan** (#4cc2d9): the operator's active choice. Selected mode button text and border, soloed channel label, monitor pair markers, focus ring, hovered drop zone. Never a fault.
- **Caution amber** (#e8a33a): a condition the operator must check. Silent channel, true peak above the limit (default −1 dBTP), colour tags assumed, dropped frames.
- **Warning red** (#ef5350): a condition that is wrong. Clip (sample peak at or above −0.1 dBFS; integer PCM never decodes to exactly 0), decode error, file not readable.

### Neutral
- **Window** (#121212): main background.
- **Panel** (#1a1a1a): top bar, transport bar, right column.
- **Control** (#262626) and **Control hover** (#303030): buttons, timeline track.
- **Divider** (#2e2e2e): 1px lines between regions and around controls.
- **Text primary** (#d6d6d6): values and button labels. Not pure white: the room is dim.
- **Text secondary** (#9a9a9a): field names, units, scales. 6.6:1 on window.
- **Text disabled** (#6b6b6b): disabled controls, the dark annunciator and the minor ticks of the timeline only. Never for information the operator must read.
- **Video surround** (#000000): letterbox around the picture.

### Meters
- **Track** (#1f1f1f), **Peak** (#6e6e6e), **RMS** (#a8a8a8, inner half-width bar), **Peak hold** (#d6d6d6, 2px line). The bar stays grey for any healthy level, so a good file peaking at −3 dBFS shows no colour. The part of the bar above the true-peak limit is amber; a clipped channel's top segment and clip light are red.

### Alpha backdrops
What shows behind the transparent pixels of a picture with alpha. These are part of the picture, not the chrome, so they may be lighter than any chrome grey.
- **Checkerboard** (default): 16px squares of **tile light** (#8c8c8c) and **tile dark** (#595959). Mid greys, so neither a light nor a dark edge hides in it, and the dim room stays dim.
- **Black** (#000000), **White** (#ffffff, pure white so an edge can be checked against it), **Gray** (#808080, half code value).

### Named rules
**The dark cockpit rule.** In the normal state no colour other than grey is on screen, except the operator's own selections in cyan. If a screenshot of a good file shows amber or red, it is a bug.

**The two-signal rule.** Colour never works alone. Every amber or red state also shows a text label ("CH 7 NO SIGNAL", "CLIP", "ASSUMED").

## Typography

**Labels and body:** Atkinson Hyperlegible Next. **Numbers, timecode, codec strings:** Atkinson Hyperlegible Mono. One family, two widths; both bundled as TTF in `assets/fonts/` (SIL OFL).

**Character:** designed by the Braille Institute so that 0/O, 1/l/I and 5/S cannot be confused, which is what a verification readout needs.

### Hierarchy
- **Timecode** (Mono 600, 28px): the transport position. Largest text on screen.
- **Readout** (Mono 400, 20px): LUFS, true peak, speed.
- **Button** (Next 600, 16px, +0.02em, uppercase): control labels.
- **Body / data** (Next or Mono 400, 14px): panel field names and values.
- **Label** (Next 600, 12px, +0.06em, uppercase): section headers, readout captions.
- **Meter scale** (Mono 400, 11px): dB scale, channel numbers.

### Named rules
**The unit rule.** A number is never shown without its unit: dBFS, LUFS, dBTP, Mb/s, fps, Hz, bit.

**The STE rule.** Labels use approved STE verbs (OPEN, CLOSE, PLAY, STOP, MEASURE, RESET) and one word per meaning. A file is "file", never also "clip" or "media". "Channel" is one audio signal; "track" is one stream that holds channels.

## Layout

Reference window 1440 × 900; minimum 1280 × 720.

- **Top bar** (56px): OPEN, file name, file summary, the version in body secondary text, the settings, and CLOSE at the right. The settings are PLAY ON OPEN, HARDWARE DECODE and COLOR CORRECTION as compact toggle buttons, then AUDIO OUTPUT (200px, the device name cut in the middle) and ALPHA BACKGROUND (as wide as its longest choice); the two selects open the shared menu. When the settings would leave the name less than 240px, they fold into one OPTIONS button whose menu holds the same controls in one column. At 1440 they show in the bar; at the 1280 minimum they fold. Hover on the version shows version, commit and build date. The empty state repeats the version under its help line.
- **Left column** (fills): alarm sidebar (168px, left of the video, from the top bar down to the timeline band), video (16:9, letterboxed in black), timeline (56px band, 40px track), transport (88px band, 64px buttons, timecode, speed). The timeline and transport keep the full width of the left column.
- **Right column** (560px default): audio meters (mode buttons, all channels, track brackets), loudness readouts (4 cells), tabbed readouts FILE, VIDEO, AUDIO, COLOR, METADATA. A handle on its left edge (8px hit area over the divider) drags the width from 400px to half the window; a double click resets it to 560px. The left column keeps at least 800px (`left-column-min`), so the transport buttons, the timecode and the speed button stay on one row: at the minimum window the column is 480px. The width saves to the settings file.
- **Right column heights**: the loudness section stays one row (106px). The tab area takes half the column; the meter bars take the room left, down to 120px (`meter-bar-min`). Below that the tab area gives up room. At 1440 × 900 the tab area is half the column.
- **Live mode**: the timeline band becomes the input bar (LIVE tag, VIDEO IN, AUDIO IN selectors); timecode shows time since open; MEASURE is hidden.
- **Drop overlay**: the whole window splits into two equal zones, PLAY IN THIS WINDOW and OPEN NEW WINDOW.
- **Empty state**: OPEN FILE and OPEN CAMERA buttons (64px), one line of help.

Spacing is a 4px grid: 4, 8, 12, 16, 24. Meter bars share the column width: 16 channels at about 29px each, 32 channels at about 13px each at the default width; the full bar is the click target.

## Elevation & Depth

Flat. No shadows. Depth comes only from the three neutral layers (window, panel, control) and 1px dividers. The drop overlay is the only layer over content, and it is an opaque dim, not a blur.

## Shapes

Radius 4px on controls and cells, 2px on small tags and channel labels, 8px on drop zones. No pills, no circles except the clip light.

## Components

- **Button**: 48px default, 40px compact (top bar, tabs, mode row), 64px transport. States: default, hover (lighter control), pressed (control-hover plus 1px text-primary border), selected (cyan text and border), focus (2px cyan ring, 2px offset), disabled (disabled text, no hover).
- **Alarm sidebar (annunciators)**: a 168px panel column with 8px padding, one annunciator per row, newest at the top, 8px between rows. It stays when no alarm is active and shows one dark "NO ALARM" annunciator, so the picture does not move. An annunciator is a control-grey row, at least 40px high, with a 4px amber or red level bar on its left edge, the STE label in text-primary (it wraps when long) and, under it, the time of the first occurrence in Mono text-secondary when the state has one. Pressing it opens the panel or seeks to the time of the fault. When the rows do not fit, the column scrolls; there is no "+n MORE".
- **Menu**: the list under OPEN, the live input selectors and AUDIO OUTPUT. A panel-colored box with a 1px divider border and 8px padding around rows of buttons. It opens below its control, or above when there is more room there, and keeps 8px from every window edge. Width: at least the control's width, at most 480px. When the rows do not fit, the menu scrolls with a visible scroll bar and opens with the selected row in view.
- **Scroll bar**: 8px wide, a window-colored track and a text-secondary handle with radius 2px; the handle is text-primary while hovered or dragged. Always visible when the content does not fit, never floating over it.
- **Long labels**: a label that does not fit its button ends with an ellipsis ("…") and hover shows the full text. File and device names cut in the middle instead, so the distinguishing end stays visible.
- **Speed button**: 64 × 64px at the right end of the transport band. The SPEED caption (label, text-secondary) sits over the value (readout, text-primary); a value wider than the button, such as −2.75×, drops to the data size. Button states apply; it shows the selected state while its menu is open, and the cursor is a horizontal resize arrow during a drag. Drag changes the speed in 0.25× steps, click opens the speed menu above the button (48px default buttons in a panel with a 1px divider border), double click sets 1×.
- **Meter channel**: clip light, bar (peak, RMS, hold, −20 dBFS reference line), channel number, monitor marker (L/R). Silent channel: number in amber. Muted: bar at 35% and number struck through. Soloed: number on cyan.
- **Mode row**: SOLO, MUTE, MONITOR, RESET. The selected mode decides what a press on a channel does.
- **Column handle**: no mark in the normal state, only the 1px divider. Hover and drag show a 2px text-secondary line and the horizontal resize pointer.
- **Loudness cell**: caption, Mono value, unit. True peak turns amber above the limit and red at clip.
- **Readout table**: field name in secondary text, value right-aligned in Mono. A caution tag ("ASSUMED") sits after the value in amber.
- **Timeline**: 40px track in the 56px band, played part in control-hover, fault marks as 3px coloured ticks on the top edge.
  - **Playhead**: 2px text-primary line with a small downward cap, from the top of the band to 4px below the track. On it sits the **playhead tag** (16px, text-primary fill, window text, meter-scale Mono): the timecode, then " · " and the frame number when known ("~" when approximate). The tag sits at the top of the band, over the top 8px of the track, and stops at the track ends so it never leaves the band; the line stays at the true time. During a scrub the playhead and its tag show the scrub time.
  - **Hover**: while the pointer is over the track and no scrub is held, a 1px text-secondary line follows it, with a **hover tag** (16px, window fill, text-primary text) that shows the timecode under the pointer. The playhead tag draws over it where they meet.
  - **Ruler**: major ticks (1px × 6px, text-secondary) at each labelled time inside the file, minor ticks (1px × 3px, text-disabled) between them, both on the bottom edge. Labels start 4px right of their tick.
  - **Elapsed and remaining**: meter-scale Mono in text-secondary under the tags, elapsed at the left end of the track, remaining with a minus sign at the right end. Same format as the tick labels.
  - The unplayed part stays plain: the view model has no buffered or measured range to show.
- **Video badges**: colour space, range and SDR/HDR in small outlined tags at the top left of the picture; amber outline when a value is assumed.
- **Video badges**: colour space, range and SDR/HDR in small outlined tags at the top left of the picture; amber outline when a value is assumed. A track with alpha adds a grey "ALPHA" tag.
- **Alpha view**: a compact button (152 × 40px) at the top right of the picture, 12px in from both edges, shown only for a track with alpha. Its text is the current view: FILL (default, grey), KEY or FILL + KEY (selected, cyan). A press or the A key goes to the next view. FILL + KEY splits the picture area into two equal halves, fill left and key right, each letterboxed in black. The key is the alpha as grey: white is opaque, black is transparent.
- **Setting toggle**: a compact button that is selected (cyan text and border) while its setting is on and default grey while it is off. The label never changes, so ON and OFF words are not needed. A press changes the setting and saves it at once; there is no settings sheet. One settings list is open at a time.

## Do's and Don'ts

- Do keep the normal state grey. Do add a text label to every colour.
- Do size anything used during playback at 48px or more.
- Do show units and the source of each value (header or measured).
- Don't add shadows, gradients, blur, glow, or animation that does not show a state change.
- Don't tint the chrome. Any hue in the UI changes how the operator sees the picture.
- Don't use amber or red for selection, or cyan for faults.
- Don't hide stats in a drawer or behind hover.
