# AnyPlay UX revision

Status: adopted by the design owner on 2026-12-15 as the target design. Styling follows Belay Lab UI (section H, added 2026-12-15). It includes the product owner's decisions on the first mock: ANALYZE FILE, the alarm sidebar as a ranked list, the larger timeline with fault ranges, IN and OUT points, and amber caution values. Tickets 075 to 089 build it. Each ticket moves its own part into DESIGN.md, SPEC.md, `theme.rs` and the labels, so the build stays whole between tickets. Section G lists the questions the product owner has not answered yet. Until one is answered, the ticket follows the recommendation in this document.

Reference render: `docs/design/mock.html`. Open it in a browser. The hash selects the state: `#main`, `#faulty`, `#range`, `#analyze`, `#progress`, `#live`, `#empty`, `#open`, `#speed`, `#settings`, `#output`, `#ch32`. Add `@1280` for the minimum window, for example `#faulty@1280`. All values are synthetic.

The sizes below were checked in the HTML mock with the web fonts. egui measures text a little differently, so each "fits" claim has a test in section F that must confirm it in the real build.

## A. Findings

File names are from `shots/out/` (rendered build) and `shots/operator/` (real app). The list goes from the finding that costs the engineer most to the one that costs least.

1. **The facts are not on the screen.** In `1440-02-normal.png` the only facts in view are "MOV, 00:02:00, 1.2 GB". Codec, frame size, frame rate, scan, color tags and audio layout each need a tab press, and only one tab shows at a time (`1280-07-tab-video.png`, `1280-07-tab-color.png`). The product is for finding these facts. Today the default view shows a container and a reel name.
2. **Settings read as values with no name and no state.** `operator/5.jpg`, `1440-02-normal.png`. "SYSTEM DEVICE" and "CHECKERBOARD" do not say what they set. "PLAY ON OPEN", "HARDWARE DECODE" and "COLOR CORRECTION" look the same on and off until one is cyan, and nothing says that cyan means on. At 1280 the same controls fold into OPTIONS (`1280-08-options.png`), so the UI has two layouts for one job, and the folded list has the same fault.
3. **Labels are cut.** `operator/4.jpg` shows "VID...", "AUD...", "COL...", "MET..." after the operator made the column narrow. "METADA..." is cut at the default width in `1440-02-normal.png` and "META..." in every 1280 shot. A cut label on a verification tool makes the operator doubt the rest of the readouts.
4. **The speed menu hides two of its six values.** `operator/2.jpg`, `1280-08-speed-menu.png`: "0...." two times. The menu rows are 64 px wide and use the proportional button font, so "0.25×" does not fit.
5. **The SPEED box changes its look with the value.** `operator/3.jpg` shows "1×" at the readout size. `operator/2.jpg` shows "1.75×" at the smaller data size. The same control has two type sizes.
6. **An alarm says little and a fault mark says nothing.** `1440-03-faulty.png`: "CH 2 CLIP 00:00:31" gives no level and no length, and the 3 px red tick on the timeline has no hover text. The engineer cannot tell one clipped sample from a second of clipping.
7. **Two time bases share the timeline with no label.** `1440-03-faulty.png`: the readout and the playhead tag show file timecode (01:00:12:05), the ruler and the end labels show time from zero (00:30, 02:00), and the alarm shows a third form (00:00:31). The engineer must convert to find the clip on the ruler. The elapsed time also sits on top of the first ruler label ("00:12" over "00:00").
8. **There is no way to work on a part of a long file.** MEASURE FILE reads all of it, and integrated loudness counts from the last seek. For a 10-minute section of a multi-hour file the engineer gets no number for the section.
9. **The timecode readout does not say where its value comes from.** A file with no timecode shows 00:00:00:00 with no mark (SPEC 4.4), and live mode shows "00:00:07:12" with no caption (`1440-05-live.png`).
10. **Missing values look like values.** `1280-07-tab-file.png`: "NOT IN HEADER" has the same color and weight as "MOV". The eye cannot pick out what the file does not give.
11. **Transport icons are ambiguous.** `1440-02-normal.png`: the first two buttons carry the same glyph, and the fifth shows a fast-forward glyph on what the spec calls +1 FRAME. PLAY does not change while the file plays.
12. **Meter details.** The scale has no unit, against the unit rule. "0" and "−6" print on top of each other in every 1280 shot. Two channels become two 210 px slabs (`1440-05-live.png`). There is a 50 px gap between the channel numbers and the track bracket. RESET, an action, looks the same as the three modes.
13. **Loudness cells are tight and unexplained.** In `1280-02-normal.png` "−23.4" touches "LUFS" and "LUFS" touches the cell edge. The caption "CH 1+2" does not say it is the loudness source, and nothing says what span INTEGRATED covers.
14. **Live mode keeps dead controls.** `1440-05-live.png`: six disabled transport buttons, an empty FILE tab, and settings that do nothing for a camera.
15. **The empty state shows false readings.** `1280-01-empty.png`: "NO AUDIO" (there is no file), "1×", a disabled MEASURE FILE with its help line.
16. **The audio output list can open empty.** `1440-08-audio-output.png` shows a menu with no rows.
17. **Four control heights are in use** (40, 48, 64 and the 48 px selector box), and tabs, modes, actions and settings share one button look.

## B. Principles for the revision

1. A fact that decides accept or reject is on screen with no press. A press gives more detail, never the first answer.
2. Our own text is never cut. A control is sized for its longest label. Names from outside (file, device) wrap to a second line. The file name in the top bar is the one place that cuts, in the middle, and the FILE tab shows it in full.
3. A value sits next to its name. A setting shows its name and its state as two separate things.
4. A readout has a fixed place and a fixed format. A new value changes the digits and nothing else.
5. One time base. Every time on screen is file timecode when the file has one.
6. A fault is one event with a kind, its data and a time or a time range. The sidebar entry and the timeline mark are two views of the same event.
7. The house rules stay: grey when normal, cyan for the operator's selection, amber and red with a text label, STE words, Atkinson Hyperlegible, no effects. Section C adds one rule for amber value text.

## C. Revised layout

### Regions

| Region | 1440 x 900 | 1280 x 720 |
| --- | --- | --- |
| Top bar | 1440 x 48 | 1280 x 48 |
| Fact strip | 1440 x 48 | 1280 x 48 |
| Left column | 880 wide | 800 wide |
| Alarm sidebar | 168 x 672 | 168 x 492 |
| Picture area | 712 x 672, picture 712 x 400 | 632 x 492, picture 632 x 355 |
| Timeline band | 880 x 52 | 800 x 52 |
| Transport band | 880 x 80 | 800 x 80 |
| Right column | 560 x 804 | 480 x 624 |

The picture has the size it has in the current build. The first pass gave it the sidebar's width, and the owner's decision to keep the sidebar takes that back.

Control heights: 64 px for transport buttons, SPEED and the two buttons of the empty state. 40 px for every other control. The 48 px default button goes away.

### Top bar (48 px)

Left to right: `OPEN` with a caret, the file or camera name (16 px, weight 600), the summary in Mono secondary ("MOV · 1.2 GB"), free space, the analyze slot (280 px), `SETTINGS`, `CLOSE`. 12 px gaps and side padding.

- OPEN opens a menu with two rows: "OPEN FILE" and "OPEN CAMERA". Each row has its key at the right in Mono secondary ("Cmd+O", "Cmd+Shift+O").
- The analyze slot holds the `ANALYZE` button with a caret. Its menu has two rows, each with the length of the work at the right in Mono secondary:
  - "ANALYZE FILE  00:02:00:00" reads the whole file.
  - "ANALYZE RANGE  00:00:30:00" reads IN to OUT. The row is disabled when no range is set.
- A menu with both rows and both lengths is the one design, with or without a range. A wrong press on a multi-hour file costs many minutes, so the choice is always stated and never taken from the state of the timeline.
- During the jobs the slot shows "ANALYZE FILE" or "ANALYZE RANGE", the percentage in Mono and `CANCEL`. The slot keeps its 280 px, so SETTINGS and CLOSE do not move. The slot is empty in live mode and in the empty state.
- Hover on each row gives the help line. For the file row it is the present line. For the range row: "Reads the file from IN to OUT."
- The version leaves the top bar. It is the last line of the settings panel and stays under the help line of the empty state.
- "ONE FILE ONLY" shows as a 12 px amber label after the summary for 10 s. It is a notice about the drop, not a fault in the file, so it is not in the sidebar.

Wording: the job family becomes ANALYZE FILE, ANALYZE RANGE, the caption ANALYZED (was MEASURED) and the state ANALYSIS FAILED (was MEASUREMENT FAILED). One word family keeps one meaning. "analyze", "analyzed" and "analysis" need adding to `crates/ui/approved_words.txt`, and SPEC 7.13 must move "analyse" out of the "not used" column.

### Fact strip (48 px)

Eight cells in one row on the panel color, with 1 px dividers between cells. Each cell has a caption (label style, secondary) over a value (data style, Mono 14 px). A tag (11 px, weight 600) sits at the right end of the caption row.

| Cell | Width at 1280 | Value example | Tags | Press opens |
| --- | --- | --- | --- | --- |
| CODEC | fills, 192 at 1280 | ProRes 422 HQ | ALPHA (grey) | VIDEO |
| FRAME SIZE | 112 | 1920×1080 | | VIDEO |
| FRAME RATE | 192 | 25 fps | VFR LIKELY, VFR | VIDEO |
| SCAN | 144 | PROGRESSIVE, INTERLACED TFF | | VIDEO |
| COLOR | 208 | BT.709 LIMITED SDR | ASSUMED, HDR · TONE-MAPPED | COLOR |
| AUDIO | 184 | 16 CH 48 kHz 24 bit, NO AUDIO | | AUDIO |
| DURATION | 120 | 00:02:00:00 | | FILE |
| BIT RATE | 104 | 184 Mb/s | | FILE |

- Values come from the header probe. When the header does not give a value, the cell shows "--" in amber and the tab row for it shows NOT IN HEADER. The narrow cells (FRAME SIZE, DURATION, BIT RATE) cannot hold the three words, and the strip is a summary of the tabs. In live mode and in the empty state "--" is grey, because no header exists. After ANALYZE FILE the cell shows the analyzed value. ANALYZE RANGE does not change the strip, because the strip describes the file.
- The codec text comes from a fixed table of short names in `anyplay-probe`, so the longest value is known and the cell is sized for it (20 characters).
- At 1440 the spare width goes to CODEC.
- The video badges leave the picture. The picture has no overlay except ALPHA VIEW and the error text.

### Caution values (new rule)

A word that stands in place of a value, or that says the player supplied the value, shows in caution amber. The word is the text label that the two-signal rule asks for.

| Amber | Not amber |
| --- | --- |
| NOT SET, NOT IN HEADER, ASSUMED, VFR LIKELY, VFR, STATS NOT AVAILABLE, TONE-MAPPED TO SDR, HDR · TONE-MAPPED, DISPLAY CORRECTION ON, and the readout caption TIMECODE NOT SET | Real values. NONE (the file states that it has none). NO AUDIO (a fact about the file). SOFTWARE, HARDWARE, CFR, PROGRESSIVE. The "~" mark. "--" in live mode and in the empty state. ANALYZED, which is a grey caption |

The rule applies in the fact strip, the tabs and the transport readout. The one short form is the amber "--" of a fact-strip cell, described above. An amber value does not add a sidebar entry. Only the states of SPEC section 9 do that.

This changes the dark cockpit rule in DESIGN.md. A good file with no reel name now shows one amber phrase in the FILE tab. The rule becomes: with a normal file, no red is on screen, no amber control or mark is on screen, and amber text appears only where the file gives no value.

### Alarm sidebar (168 px, left of the picture)

The sidebar lists the alarms that have happened in this session. It is a record, not a set of lamps.

- **Width.** The sidebar keeps its 168 px with no alarm, and shows one dark box, "NO ALARM" (40 px, divider border, disabled text). I keep the old rule that the picture does not move. An engineer who is judging the picture when a clip fires must not see it shift, and a list that appears from nothing would also move the timeline marks under the pointer.
- **One entry for each fault kind and channel set**, for example CLIP on CH 2. When the same fault happens again in another place, the entry gains a count and keeps the time of the first occurrence. Each occurrence still has its own mark on the timeline. A file that clips 200 times gives one entry that reads "200 TIMES, FIRST" and 200 marks, not 200 entries that push every other alarm out of view.
- **Order.** Warnings (red) first, then cautions (amber). In a level, states of the whole file come first (COLOR ASSUMED, STATS NOT AVAILABLE, MORE THAN 32 CHANNELS, NO AUDIO OUTPUT), then entries by the timecode of the first occurrence, earliest first.
- **Entry.** Control fill, radius 4, a 4 px level bar on the left edge, 6 px padding top and bottom, 8 px between entries. Lines, top to bottom:

| Line | Style | Example |
| --- | --- | --- |
| Kind | label style, primary, wraps if long | CLIP |
| Data | Mono 11 px, secondary | CH 2 · −0.0 dBFS |
| Count, only when above 1 | Mono 11 px, primary | 3 TIMES, FIRST |
| Time | Mono 11 px, primary | 01:00:31:00 |
| End of range, only for a range | Mono 11 px, primary | TO 01:00:31:12 |

- Data for each kind: CLIP the channel and the highest sample peak. TRUE PEAK the source and the highest value ("CH 1+2 · +0.3 dBTP"). NO SIGNAL the channel. DROPPED FRAMES the count ("12 FRAMES"). DECODE ERROR the count of frames. COLOR ASSUMED the tag names. A whole-file state has no time line.
- A fault that is still active has an open range: "FROM 01:00:02:00". When it ends, the line becomes the start and a "TO" line.
- Times are file timecode. A file with no timecode uses `HH:MM:SS.mmm` from zero, the same as the ruler.
- **Press.** A press on an entry with a time moves the playhead to the start of the first occurrence. A press on a whole-file state opens the related tab.
- **Life of an entry.** An entry stays until RESET or the next open. NO SIGNAL and TRUE PEAK no longer leave the list when the level returns, because the list is a record of what happened. The meters still show the present state.
- **Many entries.** The list scrolls with the 8 px scroll bar of DESIGN.md. The count rule keeps the list short: the worst case is one entry for each kind and channel.
- The states that end the session (CANNOT PLAY THIS FILE and the others) have an entry and also show in the picture area, as now.

### Timeline band (52 px)

The band is 52 px and the track is 36 px, half way between the build (56 and 40) and the first pass (48 and 32). Padding is 12 px above the track, for the IN and OUT caps, and 4 px below.

- **Ruler.** Labels are file timecode ("01:00:30:00") in Mono 11 px on the bottom edge, with major and minor ticks as now. Without timecode they are `HH:MM:SS`.
- **Playhead.** 2 px primary line from 6 px above the track to 4 px below. The playhead tag shows only during a scrub, because the readout under it shows the same number.
- **Fault marks.** On the top edge of the track, 12 px high, amber or red. A fault at one frame is 4 px wide. A fault that spans frames is drawn from its start to its end, and is never less than 4 px wide. Red draws over amber.
- **Hover on a mark.** A box opens above the band: panel fill, divider border, a 4 px level bar, and three lines in the styles of a sidebar entry. Line 1 is the kind ("CLIP"). Line 2 is the data ("CH 2 · −0.0 dBFS · 12 FRAMES"). Line 3 is the timecode or the range ("01:00:31:00 TO 01:00:31:12"). When marks overlap under the pointer, the box lists each of them, warnings first.
- **Press on a mark.** The playhead moves to the start of that occurrence.
- **Link to the sidebar: yes.** Hover on a mark gives its sidebar entry the hover fill and a 1 px primary outline, and scrolls it into view. Hover on an entry gives each of its marks the same outline. It costs one shared "hovered event" value in the view model, and it answers "which of these ticks is the clip" with no press.
- **Hover on the track.** The thin line and the hover tag with the timecode under the pointer, as now. The tag sits above the track so it does not cover the marks.
- **Right end of the band.** `LOOP` (40 px high, 14 px text), then the to-end readout (104 px): caption "TO END" over "−00:01:47:20" in Mono 14 px. The elapsed time leaves the band.

### IN and OUT points

A range on the ruler, set by the operator. It is not written to the file and not read from it. It lasts until the file closes.

- **Handles.** Two caps sit in the 12 px above the track: "IN" and "OUT", 11 px text, weight 600, dark text on a filled cap. The IN cap grows to the right of its position and the OUT cap to the left, so both stay inside the band.
- **No range.** The caps rest at the two ends of the track in the disabled grey. The whole file is in play. This is the state at open.
- **Range set.** The caps and a 2 px line down through the track at each point are cyan, a 2 px cyan line joins them along the top edge of the track, and the track outside the range has a darker fill (#1c1c1c). Marks and ruler labels stay visible outside the range.
- **Set with keys.** `I` sets IN at the playhead. `O` sets OUT at the playhead. `X` clears both. If IN would be at or after OUT, the other point goes back to its end of the file.
- **Set with the pointer.** Drag a cap. It moves in steps of one frame, and the hover tag shows its timecode. The picture follows the drag, as in a scrub, and the playhead returns to its place on release. Double click on a cap sends it back to its end. Hover text: "Drag to set IN. Press two times to clear." and the same for OUT.
- **Loop.** With a range set, PLAY starts at IN if the playhead is outside the range, and at OUT the play goes back to IN. `LOOP` shows this: it is selected (cyan) while the loop is on, which is the default each time a range is set. A press on LOOP, or Shift+L, turns the loop off. Then the play runs through OUT to the end of the file, and the range still sets the loudness span and ANALYZE RANGE. With no range LOOP is disabled.
- **Loudness.** The second caption line of the loudness section names the span (below). With a range, INTEGRATED and TRUE PEAK count only audio between IN and OUT. They clear when a point moves and at each pass through IN, so at OUT the cells hold the values for one full pass of the range. During a pass they cover IN to the playhead. ANALYZE RANGE gives the same numbers without a play.
- **ANALYZE RANGE.** The jobs read only IN to OUT. Results show in the tabs with the caption "ANALYZED · IN 01:10:00:00 TO OUT 01:20:00:00", and faults found get marks and sidebar entries. The fact strip and the "~" on the frame number do not change: an exact frame number needs the whole file.
- **Live mode.** No range, no caps, no LOOP.

### Transport band (80 px)

Left to right, 8 px gaps:

| Control | Size | Face | Hover text |
| --- | --- | --- | --- |
| GO TO START | 56 x 64 | bar-and-triangle glyph over "START" | GO TO START (Home) |
| −1 FRAME | 56 x 64 | "−1" in Mono 20 px over "FRAME" | −1 FRAME (Left arrow) |
| PLAY BACKWARD | 72 x 64 | left triangle over "BACKWARD" | PLAY BACKWARD (J) |
| PLAY / STOP | 96 x 64 | right triangle over "PLAY". During a play: square over "STOP" | PLAY (Space, L) or STOP (Space, K) |
| +1 FRAME | 56 x 64 | "+1" over "FRAME" | +1 FRAME (Right arrow) |
| GO TO END | 56 x 64 | triangle-and-bar glyph over "END" | GO TO END (End) |

Captions are 11 px, weight 600, secondary. Glyphs are 24 px.

Readout block, 200 px wide, 16 px after the last button, three lines:

1. Caption, label style: "TIMECODE", or "TIMECODE · DF" for drop-frame, or "TIMECODE NOT SET" in amber when the file has none and the count starts at 00:00:00:00. In live mode "TIME SINCE OPEN".
2. The timecode in the timecode style (Mono 600, 28 px). Live mode shows `HH:MM:SS` with no frame field.
3. "FRAME ~305" in Mono 14 px secondary. The frame rate leaves this line. It is in the fact strip.

SPEED, at the right end: 104 x 64 px. Caption "SPEED" over the value in the readout style (Mono 20 px). Section D has the format.

At 1280 the band uses 768 of 776 px. No gap shrinks and nothing leaves the band, so the narrow rules in SPEC 7.7 go away. Live mode shows the readout block only, at the left.

### Right column

Default 560 px at 1440 and 480 px at 1280. The handle stays. The minimum goes from 400 to 440 px, the width at which the loudness cells and the tab strip fit.

**Mode row (56 px band).** `SOLO`, `MUTE`, `MONITOR` are one joined control at the left, 40 px high, each segment as wide as its label plus 16 px padding each side. The selected mode has cyan text and border. `RESET` is a separate button at the right end.

**Meters.**
- Scale column 36 px with "dBFS" under it, level with the channel numbers.
- Bars share the width, 2 px apart, and are at most 40 px wide.
- Bar height: 120 px minimum. Scale labels are 12 px high, so "0" and "−6" are 12 px apart at the minimum and do not touch.
- Above each bar an 8 px clip light. Under each bar the channel number (Mono 11 px), then the monitor marker L or R in cyan.
- With more than 16 channels the numbers alternate between two rows, so each number stays whole at 13 px a bar.
- The track bracket sits 4 px under the numbers.
- When the file has no audio the area shows "NO AUDIO" as now. In the empty state it shows nothing.

**Loudness (128 px band).** Two caption lines, each 18 px, then a 2 x 2 grid of cells.
- Line 1: "LOUDNESS · CH 1+2" or "LOUDNESS · TRACK 2".
- Line 2, the span of the integrated value: "INTEGRATED · FROM 01:00:02:00" with no range, "INTEGRATED · IN 01:10:00:00 TO OUT 01:20:00:00" with a range. The times are Mono 11 px. The longest line needs about 345 px and the minimum column gives 416 px.
- Cells, 36 px high: caption at the left, value (Mono 20 px) and unit (12 px, in a fixed 32 px slot) at the right. Order: MOMENTARY, SHORT-TERM, then INTEGRATED, TRUE PEAK. True peak turns amber and red as now.

**Tabs.** A strip, not five boxes: 40 px high, 1 px divider under it, labels in 14 px weight 600 with +0.04em. Each tab is as wide as its label plus 10 px each side, and the spare width is shared equally. The selected tab has cyan text and a 2 px cyan line on the bottom edge. The five labels need about 382 px and the minimum column gives 416 px. In live mode FILE is disabled.

Tab content: rows 28 px high, name at the left in secondary text, value at the right in Mono. A long value wraps and stays right-aligned. Caution values are amber. The FILE tab gains a NAME row with the full file name. The analyze button leaves the FILE tab. Its results stay there.

Heights: the mode row and the loudness band are fixed. The meter section needs at least 186 px and the tab content at least 180 px. Spare height is shared equally between the bars and the tab content. At 1280 x 720 the tab content shows 6 rows. At 1440 x 900 it shows 9.

### Settings panel

`SETTINGS` in the top bar opens one panel under the button, right-aligned to it, 560 px wide, panel color, 1 px divider border. The same panel shows at every window size. Esc, a press outside, or a press on SETTINGS closes it.

Five rows, each at least 56 px, with a 1 px divider under each. The name is at the left (14 px, weight 600) and the control is in a 320 px column at the right.

| Name | Control | Line under the name |
| --- | --- | --- |
| PLAY ON OPEN | `OFF` `ON`, two joined 72 px segments | |
| HARDWARE DECODE | `OFF` `ON` | Applies at the next open. |
| COLOR CORRECTION | `OFF` `ON` | Uses the display profile. |
| AUDIO OUTPUT | a 320 px button with the device name and a caret | |
| ALPHA BACKGROUND | `CHECKERBOARD` `BLACK` `WHITE` `GRAY`, four joined segments (128, 64, 64, 64 px) | |

The selected segment has cyan text and border. The last line of the panel is the build: "AnyPlay 0.1.0 · a1b2c3d · 2026-12-01".

The AUDIO OUTPUT button opens a list under it, 320 px wide. "SYSTEM DEVICE" is always the first row. A long device name wraps to a second line and the row grows.

### Empty state

The regions keep their places. The picture area shows `OPEN FILE` and `OPEN CAMERA` (64 px), the help line and the version. Fact cells show "--" in disabled text. The sidebar shows "NO ALARM". The timeline track is empty, with no caps. The transport is disabled and the readout shows "--:--:--:--". The meter area is blank. The loudness cells show "--". The tab labels are disabled and the tab area is blank.

### Not changed

The drop overlay, ALPHA VIEW, the column handle, the scroll bar, the colors and the fonts.

## D. The four complaints

**1. Speed values change the SPEED box.** The box is 104 x 64 px for every value. The text is one format: an optional minus sign in a reserved column, one digit, a point, two decimals and the times sign. Examples: " 1.00×", " 0.25×", " 1.75×", "−2.00×", " 8.00×". It is always the readout style (Mono 20 px). The rule "a wide value drops to the data size" is deleted.

**2. The speed menu hides values.** The menu is 104 px wide, the width of the box, and opens above it. Its six rows are 40 px high and read "0.25×", "0.50×", "1.00×", "1.50×", "2.00×", "4.00×" in Mono 16 px. Every row has five glyphs, so none is cut and the points line up.

**3. Cut labels.** Three rules replace "a label that does not fit ends with an ellipsis".
- A control is as wide as its longest label. Tabs, segments and menu rows take their width from the text.
- A menu is as wide as its widest row, up to 480 px. A device name that is wider wraps.
- The right column cannot go below 440 px, the width that the tab strip and the loudness cells need.

One test walks every label in `labels.rs` at 1280 x 720 and at the minimum column, and fails if any is elided.

**4. Settings in the top bar.** The five controls leave the top bar and OPTIONS is deleted. One `SETTINGS` button opens the panel in section C at every window size. Each row has the name of the setting at the left and its state at the right. A switch shows both words, OFF and ON, and the current one is cyan. "SYSTEM DEVICE" now sits in a row named AUDIO OUTPUT.

## E. Changes to the documents

**DESIGN.md**
- Remove: `button` 48 px height, `button-audio-output`, the rule for long labels, the text about OPTIONS and setting toggles, the video badges, the playhead tag at rest, the "+n MORE" text.
- Change: top bar 56 to 48. Timeline band 56 to 52, track 40 to 36. Transport band 88 to 80. `button-speed` width 64 to 104. `right-column-min` 400 to 440. `button-transport` width 72 to 56, with 72 for PLAY BACKWARD and 96 for PLAY. The annunciator gets the five-line entry of section C. Fault marks 3 px ticks to 12 px high marks and ranges. Tab area rule from "half the column" to the shared spare height. The dark cockpit rule gets the new wording for amber value text.
- Add: `fact-strip` (48 px), `fact-cell` widths, `segment`, `tab` (40 px, 2 px line), `settings-panel` (560 px, 320 px control column), `meter-bar-max` (40 px), `transport-caption` (11 px, weight 600), `tag` (11 px, weight 600), `timeline-to-end` (104 px), `timeline-cap` (12 px high), `timeline-range` (2 px cyan line), `timeline-outside` (#1c1c1c), `mark-tip`, the caution value rule.

**SPEC.md**
- 4.3: keys I, O, X and Shift+L. PLAY with a range. 4.4: the readout caption says "TIMECODE NOT SET".
- 5.3: live mode has no transport buttons, no range and no LOOP. The readout is `HH:MM:SS` with the caption "TIME SINCE OPEN".
- 6.2: integrated loudness and true peak count IN to OUT when a range is set.
- 7.2: regions. 7.3: top bar without settings, with the analyze slot and its menu. 7.4: the sidebar as a ranked record with counts, ranges and data. 7.5: the joined mode control. 7.6: the two caption lines. 7.7: the 52 px band, ruler in timecode, range marks, mark hover and press, the link to the sidebar, IN and OUT, LOOP, the to-end readout, the speed format and menu, no narrow rules. 7.8: tab strip, the NAME row, ANALYZED captions with a range. 7.9: deleted, replaced by the fact strip. 7.12: the settings panel. 7.13: ANALYZE replaces MEASURE, ANALYZED replaces MEASURED, plus the new words. 7.14: the gap table is closed by this proposal.
- 8: the jobs take an optional IN and OUT.
- 9: MEASUREMENT FAILED becomes ANALYSIS FAILED. The "Clears" column changes to RESET or next open for NO SIGNAL and TRUE PEAK. ONE FILE ONLY is a top-bar notice. A new column says which values are amber text.

**labels.rs and approved_words.txt**
- Rename: MEASURE FILE to ANALYZE FILE, MEASURED to ANALYZED, MEASUREMENT FAILED to ANALYSIS FAILED, HELP_MEASURE to the analyze help line.
- Add: ANALYZE, ANALYZE RANGE, "Reads the file from IN to OUT.", IN, OUT, LOOP, "{n} TIMES, FIRST", "TO {t}", "FROM {t}", "{n} FRAMES", SETTINGS, ON, OFF, START, END, BACKWARD, TO END, TIMECODE, TIMECODE NOT SET, TIME SINCE OPEN, LOUDNESS, "INTEGRATED · FROM {t}", "INTEGRATED · IN {a} TO OUT {b}", NAME, AUDIO, "Uses the display profile.", the two cap hover lines, the fact-strip value words (TFF, BFF, LIMITED, FULL), key names I, O, X.
- Remove: OPTIONS. FILE and CAMERA as menu rows become OPEN FILE and OPEN CAMERA.
- Change: the speed text format. CH {n} CLIP and CH {n} NO SIGNAL split into a kind line and a data line.
- New words for `approved_words.txt` and the STE review: analyze, analyzed, analysis, range, in, out, loop, times, first, settings, on, off, since, from, to, loudness, name.

**GLOSSARY.md**: add fact strip, range, IN point, OUT point, occurrence, caution value. Change MEASURE FILE to ANALYZE FILE.

## F. Tickets

AGENTS.md says tickets do not edit DESIGN.md, `mock.html` or PRODUCT.md. So the design owner makes one docs commit first, and the tickets follow it. Each ticket lands alone and leaves the build whole.

**Step 0, design owner: adopt the revision.** One commit that edits DESIGN.md, SPEC.md, GLOSSARY.md, replaces `mock.html` with `mock-revised.html`, and changes the tokens in `theme.rs` so that `theme_matches_design_md` passes. No widget changes.

**075 ui: add the fit rule for labels and menus.** A helper sizes a control from its longest label, and a menu from its widest row up to 480 px. Names from outside wrap. The ellipsis path stays only for the file name in the top bar. Tests: `no_label_elides_at_min_window`, `menu_is_as_wide_as_its_longest_row`, `device_name_wraps_in_menu`, `file_name_cuts_in_the_middle`.

**076 ui: fix the speed readout and menu.** The 104 x 64 px box, the fixed text format and the six-row menu of section D. Tests: `speed_text_has_two_decimals`, `speed_readout_keeps_its_size_for_every_value`, `speed_menu_shows_every_value`, `speed_menu_is_as_wide_as_the_button`.

**077 ui: draw the tabs as a strip.** Tabs take their width from the label and share the spare. The column minimum becomes 440 px. FILE is disabled in live mode, and the FILE tab gains the NAME row. Tests: `tab_labels_fit_at_min_column`, `selected_tab_has_cyan_line`, `file_tab_is_disabled_in_live_mode`, `file_tab_shows_full_name`.

**078 ui, app: move the settings to one panel.** The joined segment control, the SETTINGS button and panel, the audio output list with SYSTEM DEVICE always present, the version line. The five top-bar controls and OPTIONS are deleted. The settings file does not change. Tests: `settings_panel_names_each_setting`, `switch_shows_off_and_on`, `selected_segment_is_cyan`, `audio_output_list_always_has_system_device`, `top_bar_has_no_setting_controls`, `settings_panel_is_the_same_at_1280_and_1440`.

**079 ui, app: rename MEASURE to ANALYZE and move it to the top bar.** The label renames, the new words in `approved_words.txt`, the 280 px slot with the `ANALYZE` menu, the progress and CANCEL. The ANALYZE RANGE row exists and is disabled until ticket 087. Tests: `labels_use_approved_words` (existing, with the new words), `no_label_says_measure`, `analyze_button_is_in_top_bar`, `analyze_menu_shows_file_length`, `analyze_progress_keeps_slot_width`, `analyze_slot_is_empty_in_live_mode`, `one_file_only_shows_in_top_bar`.

**080 probe, ui: add the fact strip.** The short codec name table in `anyplay-probe`, the eight cells, the tags, the press that opens a tab. The video badges are deleted. Tests: `codec_short_name_is_at_most_20_characters`, `fact_strip_shows_header_facts`, `fact_strip_fits_longest_values_at_1280`, `fact_cell_press_opens_related_tab`, `color_cell_shows_assumed_tag`, `picture_has_no_badges`.

**081 ui: show caution values in amber.** One function classes a value word as a caution value, and the fact strip, the tabs and the readout caption use it. Tests: `caution_value_words_are_amber`, `none_and_no_audio_are_not_amber`, `caution_value_adds_no_sidebar_entry`, `good_file_shows_no_red_and_no_amber_mark`.

**082 meters, player, ui: record faults as events with ranges.** A fault event has a kind, a level, its data, a start and an optional end. Clip, true peak, no signal, dropped frames and decode error produce events. Adjacent frames of one fault join into one range. The view model holds occurrences grouped by kind and channel. Tests: `clip_on_adjacent_frames_is_one_range`, `fault_event_has_kind_data_and_time`, `open_fault_has_no_end`, `occurrences_group_by_kind_and_channel`.

**083 ui: show the alarm sidebar as a ranked record.** The five-line entry, the count rule, the order, the scroll, the press that seeks, entries that stay until RESET. Tests: `sidebar_lists_only_alarms_that_happened`, `sidebar_keeps_its_width_with_no_alarm`, `warnings_rank_above_cautions`, `entries_in_a_level_rank_by_first_time`, `repeat_fault_adds_a_count_not_an_entry`, `entry_shows_range_for_a_fault_that_spans_frames`, `entry_press_goes_to_first_start`, `entry_stays_after_level_returns`, `sidebar_scrolls_when_entries_do_not_fit`.

**084 ui: revise the timeline.** The 52 px band and 36 px track, ruler labels in file timecode, the to-end readout, the playhead tag only during a scrub, marks and ranges, the hover box, the press that seeks, the hover link with the sidebar. Tests: `ruler_labels_use_file_timecode`, `to_end_readout_has_minus_sign`, `playhead_tag_shows_only_during_scrub`, `fault_range_is_drawn_from_start_to_end`, `fault_mark_is_at_least_4_px_wide`, `mark_hover_shows_kind_data_and_time`, `mark_press_goes_to_its_start`, `mark_hover_highlights_sidebar_entry`, `entry_hover_highlights_its_marks`.

**085 ui: caption the transport and the readout.** The six buttons with glyph and caption, PLAY that becomes STOP, the readout caption, the frame line without the frame rate. Tests: `transport_buttons_have_captions`, `play_button_reads_stop_during_a_play`, `readout_caption_says_not_set_without_file_timecode`, `readout_caption_says_df_for_drop_frame`, `transport_fits_at_1280_with_no_shrink`.

**086 player, ui: add IN and OUT points and the loop.** The range in the session state, the caps, keys I, O and X, the drag and the double click, the range look on the track, LOOP and Shift+L, PLAY inside the range (mpv `ab-loop-a` and `ab-loop-b`). Tests: `key_i_sets_in_at_playhead`, `key_o_sets_out_at_playhead`, `key_x_clears_the_range`, `in_after_out_resets_out`, `cap_drag_moves_in_frame_steps`, `cap_double_click_clears_its_point`, `caps_rest_at_the_ends_with_no_range`, `range_is_cyan_on_the_track`, `loop_is_on_when_a_range_is_set`, `loop_off_plays_through_out`, `loop_is_disabled_with_no_range`, `live_mode_has_no_range`. Long test: `play_loops_from_out_to_in`.

**087 jobs, probe, meters, ui: analyze the range.** The jobs take an optional start and end and pass them to the tools. The ANALYZE RANGE row turns on with a range and shows the range length. Results carry the range in their caption. Tests: `analyze_range_row_is_disabled_with_no_range`, `analyze_menu_shows_range_length`, `range_job_passes_in_and_out_to_the_tool`, `range_results_caption_names_in_and_out`, `range_analysis_keeps_the_approximate_frame_mark`, `range_analysis_does_not_change_the_fact_strip`. Long test: `analyze_range_reads_only_the_range`.

**088 meters, ui: revise the meters and the loudness cells.** The joined mode control with RESET apart, the 40 px bar limit, the dBFS unit, the staggered numbers, the bracket gap, the 2 x 2 grid, the two caption lines, integrated loudness and true peak for IN to OUT, the shared spare height. Tests: `reset_is_apart_from_the_modes`, `meter_bar_is_at_most_40_px_wide`, `meter_scale_has_unit`, `scale_labels_do_not_overlap_at_min_height`, `channel_numbers_stagger_above_16_channels`, `loudness_cells_fit_at_min_column`, `loudness_caption_names_the_span`, `loudness_caption_names_in_and_out_with_a_range`, `integrated_counts_only_inside_the_range`, `integrated_clears_when_a_point_moves`.

**089 ui: clean live mode and the empty state.** Live mode draws no transport buttons, shows "TIME SINCE OPEN" and opens its lists above the band. The empty state shows no reading that is not true. Tests: `live_mode_draws_no_transport_buttons`, `live_readout_has_no_frame_field`, `live_list_opens_above_the_band`, `empty_state_has_no_meter_note`, `empty_fact_cells_show_no_value`.

Tickets 075 to 079 move no region and can go to the operator as one early build that answers the four complaints. 082 must land before 083 and 084. 086 must land before 087 and before the range part of 088.

## H. Styling: Belay Lab UI

The product owner chose Belay Lab UI for the styling on 2026-12-15. Source: https://raw.githubusercontent.com/belaylab/ui/refs/heads/main/llms.txt, with `GUIDE.md` and `css/bl.tokens.css` from https://github.com/belaylab/ui (Unlicense; fonts SIL OFL 1.1). Pinned at tag v0.2.3 (2026-12-16; first pinned at commit `ed309eca7de6`). Belay Lab UI is a web kit, so AnyPlay takes its tokens and rules, not its CSS: `theme.rs` holds the dark values below (and the light values, in `DESIGN.md` `colors-light`), and the egui widgets follow the rules. Where this section and sections A to G disagree about color, type, radius, spacing or state style, this section wins. Sections A to G still own layout, sizes of regions, label text and behavior.

### Theme and density

- Dark and light themes (ticket 111). The THEME setting is SYSTEM, DARK or LIGHT; the default is SYSTEM, which follows the OS. `theme.rs` holds both palettes, and `DESIGN.md` lists the light values in `colors-light`. The picture surround and the alpha backdrops stay dark in both themes, because the operator judges the picture against a dark field. The light values are those of Belay Lab UI at the pinned commit.
- Density 2 (the kit default) for the whole app. A setting for density 1 or 3 is out of scope.
- Scale with `pixels_per_point`, never by changing token values in code.

### Token map (dark values)

| DESIGN.md token today | Belay token | Value |
| --- | --- | --- |
| `window` #121212 | `surface-base` | #0f1012 |
| (input well, picture surround stays #000000) | `surface-sunken` | #0f1012 |
| `panel` #1a1a1a | `surface-raised` / `surface-overlay` / `surface-high` | #17191c |
| `control` #262626 | `surface-control` | #24272c |
| `control-hover` #303030 | `surface-hover` | #30343a |
| `divider` #2e2e2e | `edge-soft` | #30343a |
| (control outline) | `edge` | #6b727c |
| (panel rim) | `edge-hard` | #000000 |
| `text-primary` #d6d6d6 | `text` | #ffffff |
| `text-secondary` #9a9a9a | `text-muted` | #a9b0ba |
| `text-disabled` #6b6b6b | `text-disabled` | #ffffff at 36% |
| `select-cyan` #4cc2d9 | `accent` (focus and items selected to act on only) | #45bdf0, hover #7dd1f5 |
| (location: selected tab) | `current` | #ffffff |
| (value: pressed, on, selected segment) | `latch`, ink `text-on-latch` | #a9b0ba, ink #17191c |
| `caution-amber` #e8a33a | `status-warn`, fill `status-warn-fill`, lamp `lamp-warn` | #f5d60a, fill #f5d60a, lamp #ffd60a |
| `warning-red` #ef5350 | `status-error`, lamp `lamp-error` | #ff7b7f, lamp #ff5257 |
| (new) no data, kept for later use | `status-idle`, lamp `lamp-idle` | #c59bff, lamp #b57bff |
| (new) info | `status-info` | #45bdf0 |
| (new) positive finish | `confirm` | #5ccf8f |
| meter colors, `video-surround` | no Belay token | keep as app tokens (`ap-` prefix) |

Fonts stay: Atkinson Hyperlegible Next for the UI, Atkinson Hyperlegible Mono for every number the operator compares (`font-num`). AnyPlay has no headings, so Inter is not bundled.

Sizes at density 2 (16 px root): text 12, 13, 14, 15, 19, 24 px (`text-2xs` to `text-xl`); weights 400, 500, 700; space 2, 4, 7, 9, 14, 16, 18, 22, 28, 38 px (`space-1` to `space-10`); control height 36 px, small 30 px, large 44 px; radius 8 px for controls and inputs, 10 px for panels and overlays, 4 px for marks, 99 px for chips; hairlines 1 px; accent bar 2 px; scroll bar 10 px with a 3 px inset, thumb #6b727c, hover #a9b0ba.

Mapping of the sizes in sections C and D:
- Every 40 px control becomes `control-h` (36 px). The 64 px transport buttons, SPEED and the empty-state buttons stay 64 px as the app token `ap-transport-h`, because the kit has no control that size.
- AnyPlay spacing 4, 8, 12, 16, 24 maps to `space-2`, `space-4`, `space-5`, `space-6`, `space-8` (4, 9, 14, 16, 22 px).
- Region sizes (top bar, fact strip, sidebar, timeline band, columns) stay as sections C and D give them. They are AnyPlay layout, and Belay's `toolbar-h` (48 px) and `tab-h` (40 px) match them.
- The fit rule of ticket 075 still holds. Belay lets a bare tab label cut; AnyPlay does not.

### Rules that change sections A to G

1. **One accent.** The accent shows focus, and items the operator selects to act on: the IN to OUT range (ANALYZE RANGE acts on it), the hovered or pressed sidebar entry and its timeline marks. The selected tab, the selected meter mode, an ON segment, the selected settings segment, the open SPEED menu and the monitor marks L and R are location or values, so they are neutral: the tab uses `current` (white text and a 2 px white line), a latched button or segment uses the `latch` fill with `text-on-latch` ink. This replaces "cyan is the operator's selection" in DESIGN.md.
2. **Status set.** Only ok, warn, error, info, override and idle carry color, always with a word. Ok is grey. AnyPlay maps its states: CLIP, TRUE PEAK over the limit, DECODE ERROR, CANNOT PLAY THIS FILE and the other warnings of SPEC 9 use `status-error`; the cautions use `status-warn`; NO AUDIO OUTPUT uses `status-warn`.
3. **Caution values (section C) use warn.** NOT IN HEADER, NOT SET, STATS NOT AVAILABLE, TIMECODE NOT SET, ASSUMED, VFR LIKELY, VFR, TONE-MAPPED TO SDR, HDR · TONE-MAPPED and DISPLAY CORRECTION ON use `status-warn` (yellow), as the product owner asked: the file gives no value, or the player supplied or doubts it. Belay's GUIDE shows no data as idle (purple); AnyPlay does not follow that rule for value words now. Open question 11 asks whether no-data words should move to idle.
4. **Lamps and dots.** The alarm sidebar level bar and the timeline marks use the lamp colors (`lamp-error`, `lamp-warn`). A sidebar entry for an alarm the operator has not pressed or hovered yet may pulse its level bar (Belay `dot--pulse`), off under reduced motion. Belay has no sorted alarm list (its GUIDE lists it as a gap), so the ranked sidebar of section C is AnyPlay's own component built from kit tokens.
5. **Panels and overlays.** Panels are `surface-raised` with a 1 px `edge-hard` rim and 10 px radius. Menus, the mark hover box and the settings panel are overlays: `surface-overlay`, 10 px radius, and the kit's overlay shadow: a 1 px `shadow-rim` and a soft shadow (0 8px 24px, `shadow-block`), drawn as an egui shadow. Only overlays have a shadow.
6. **Buttons.** Raised `surface-control` blocks with a 1 px `edge` outline, 8 px radius, `surface-hover` on hover, a 2 px accent focus ring that is never removed. Danger style only for irreversible actions; AnyPlay has none, so it does not use it. A job in progress shows a spinner before the label.
7. **Switches show confirmed state.** HARDWARE DECODE applies at the next open, so it is a setting, not a device switch: the OFF and ON segments latch at once. COLOR CORRECTION and ALPHA BACKGROUND change the picture at once and latch at once. No setting in AnyPlay waits for a device.
8. **Words.** Belay asks for ASD-STE100 with one word for each meaning. AnyPlay already does this; `approved_words.txt` is the app dictionary the kit asks for.

### What Belay adds that AnyPlay does not take now

Window state frames, toasts, banners, the save bar, routing tokens, density switching and guarded (arm then fire) actions. None has a use in AnyPlay v1. A later ticket can add a window state frame for CANNOT PLAY THIS FILE if the owner wants one.

## G. Open questions for the product owner

1. COLOR CORRECTION changes the picture the engineer judges. By the new caution rule the COLOR tab shows "DISPLAY CORRECTION ON" in amber. Should the COLOR cell of the fact strip also carry a tag while it is on?
2. ALPHA BACKGROUND stays in the settings panel. An engineer who checks a key may want it next to ALPHA VIEW on the picture. Which is right for your operators?
3. The true-peak limit (−1 dBTP) is called a setting in SPEC section 9 and has no control. Should the panel get a sixth row for it?
4. Speed reads "1.00×" where it read "1×". The fixed format is what keeps the box stable. Is the longer text acceptable?
5. The transport captions use short words (START, END, BACKWARD) and the hover text keeps the full STE label. Does the STE reviewer accept the short captions?
6. Live mode shows time since open as `HH:MM:SS`. Do you want frames there, counted at the mode's frame rate?
7. The rename covers the whole word family: ANALYZED for MEASURED and ANALYSIS FAILED for MEASUREMENT FAILED. Your note named only the button. Confirm the other two.
8. The range lasts until the file closes and is not saved. Should the same file open again with its last range?
9. With a range, the live INTEGRATED cell is complete only at OUT. Should it show the value in secondary text until a full pass has played?
10. Do you want keys for "go to the next fault mark" and "go to the previous fault mark"? A press on a sidebar entry goes to the first occurrence only.
11. Every caution value is warn yellow now (section H, rule 3). Belay Lab UI shows "no data" in idle purple. Do you want NOT IN HEADER, NOT SET, STATS NOT AVAILABLE and TIMECODE NOT SET in purple, so they read apart from ASSUMED and VFR?
