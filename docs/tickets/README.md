# Tickets

One ticket is one commit. Each ticket file gives the goal, the files it owns, what it depends on, what can run next to it, and its acceptance tests by name. A ticket is done when those tests exist with those names and pass, and the fast group passes.

Rules for parallel work:

- Two tickets can run at the same time if neither depends on the other and they own different files.
- A ticket edits only the files that it owns. The app tickets 042 to 049 all edit `crates/app/src/session.rs`, so they are serial.
- Tests marked "Long" run through `cargo xtask test-long`. Tests marked "Manual" need a person, and the result goes in the commit message.
- If spike 001 rejects a design, update the ADR and the tickets that the spike's results file names before anyone starts them.

## Waves

Tickets in one wave can run in parallel once the waves before them are done. A ticket can start earlier if its own "Depends on" list is done.

| Wave | Tickets | What exists after it |
| --- | --- | --- |
| 0 | 001, 002 | Spike results. Empty workspace |
| 1 | 003, 005, 006, 008, 009, 010, 012, 015, 016, 024, 028, 029 | macOS deps, fast CI, audio test media, the pure parsers and models, theme and fonts |
| 2 | 004, 007, 017, 018, 019, 025, 026, 030 | Windows deps, video test media, filter strings, tap reader, player core, device URLs, labels and buttons |
| 3 | 011, 014, 020, 021, 022, 023, 027, 031 | Header probe, loudness scan, render, transport, tap in the player, live open, the UI contract |
| 4 | 013, 032, 033, 034, 035, 039, 040, 041, 042 | Packet scan, most UI regions, the first runnable app |
| 5 | 036, 037, 038, 043 | The other tabs, transport in the app |
| 6 | 044, then 045, 046, 047, 048, 049 in order | The full app and the release loop |
| 7 | 050, 051, 052 | Budgets checked, both packages |
| 8 | 053, 054 | Long CI with packages, manual checklist |

## Dependency graph

```mermaid
graph TD
  001[001 spike] --> 003[003 deps macOS]
  002[002 workspace] --> 003
  002 --> 005[005 CI fast]
  002 --> 006[006 media audio]
  002 --> 008[008 probe model]
  002 --> 009[009 timecode]
  002 --> 010[010 color map]
  002 --> 012[012 jobs]
  002 --> 015[015 tap parser]
  002 --> 016[016 meter model]
  002 --> 024[024 capture macOS]
  002 --> 028[028 theme]
  002 --> 029[029 fonts]
  003 --> 004[004 deps Windows]
  005 --> 004
  006 --> 007[007 media video]
  001 --> 017[017 filter strings]
  012 --> 018[018 tap reader]
  015 --> 018
  003 --> 019[019 player core]
  024 --> 025[025 capture Windows]
  001 --> 026[026 device URL]
  024 --> 026
  028 --> 030[030 labels, buttons]
  029 --> 030
  003 --> 011[011 header probe]
  007 --> 011
  008 --> 011
  012 --> 011
  011 --> 013[013 packet scan]
  006 --> 014[014 loudness scan]
  012 --> 014
  015 --> 014
  017 --> 014
  019 --> 020[020 render]
  007 --> 021[021 transport]
  019 --> 021
  006 --> 022[022 tap in player]
  017 --> 022
  018 --> 022
  019 --> 022
  010 --> 023[023 video values]
  019 --> 023
  019 --> 027[027 live open]
  026 --> 027
  008 --> 031[031 view model, shell]
  009 --> 031
  010 --> 031
  016 --> 031
  024 --> 031
  030 --> 031
  031 --> 032[032 top bar, fault strip]
  031 --> 033[033 timeline, transport]
  031 --> 034[034 meters]
  031 --> 035[035 FILE tab, measure]
  035 --> 036[036 VIDEO, AUDIO tabs]
  035 --> 037[037 COLOR tab, badges]
  035 --> 038[038 METADATA tab]
  031 --> 039[039 drop overlay]
  031 --> 040[040 live input bar]
  031 --> 041[041 settings, errors]
  020 --> 042[042 app window]
  031 --> 042
  021 --> 043[043 app transport]
  033 --> 043
  042 --> 043
  022 --> 044[044 app meters]
  034 --> 044
  043 --> 044
  013 --> 045[045 app probe, jobs, faults]
  014 --> 045
  023 --> 045
  032 --> 045
  036 --> 045
  037 --> 045
  038 --> 045
  044 --> 045
  039 --> 046[046 app drop, new window]
  045 --> 046
  025 --> 047[047 app live]
  027 --> 047
  040 --> 047
  046 --> 047
  041 --> 048[048 app settings]
  047 --> 048
  048 --> 049[049 release loop]
  049 --> 050[050 bench]
  049 --> 051[051 package macOS]
  004 --> 052[052 package Windows]
  049 --> 052
  051 --> 053[053 CI long, packages]
  052 --> 053
  051 --> 054[054 checklist]
  052 --> 054
```

The graph shows the main edges. The "Depends on" line in each ticket is the full list.

## Tracks

Five tracks can each have one builder for most of the project.

| Track | Tickets | Crates |
| --- | --- | --- |
| Build and test base | 003, 004, 005, 006, 007, 053 | `deps/`, `xtask`, `.github` |
| Probe and jobs | 008, 009, 010, 012, 011, 013 | `probe`, `jobs` |
| Meters and player | 015, 016, 017, 018, 019, 020, 021, 022, 023, 014 | `meters`, `player` |
| Capture and live | 024, 025, 026, 027 | `capture`, `player/src/live.rs` |
| UI | 028, 029, 030, 031, then 032 to 041 in any order | `ui`, `assets/fonts` |

The app track (042 to 049) starts when 020 and 031 are done and takes one builder. Packaging and the checklist (050 to 054) close the project.

## Critical path

001, 003, 019, 022, 044, 045, 049, 051, 053. The spike and the native deps build decide the date. Start 003 the day the spike gives its configure flags, and start 004 as soon as 003 builds, because Windows CI rounds are slow.

## Wave 9: operator feedback (December 2026)

Tickets 056 to 074 come from operator feedback after the first builds. They run in parallel, one cloud session and one pull request each. The design owner asked for the UI changes, so these tickets may edit `DESIGN.md`, `docs/design/mock.html` and `theme.rs` for their own section.

| Ticket | Area | Shares files with |
| --- | --- | --- |
| 056 DNxHD and DNxHR | deps, gen-media, probe | 057 |
| 057 AVI video | deps, gen-media, app | 056 |
| 058 Crash log | app | none |
| 059 ProRes on Windows | player, gen-media | 058 for data |
| 060 Drop overlay on Windows | app | none |
| 061 Alarm sidebar | ui | 062 |
| 062 No audio note | ui, app | 061, 066 |
| 063 Playhead | ui | none |
| 064 Alpha background, key/fill | ui, app, player | 059 (gen-media) |
| 065 Speed control | ui, app | none |
| 066 L, R, M, X routes | meters, ui, app | 062 |
| 067 Menus and long labels | ui widgets, menus | 061, 064, 065 |
| 068 Live latency | player, capture | none |
| 069 Version number | ui, app | 070 |
| 070 Settings in the top bar | ui, app | 061, 064, 067, 069 |
| 071 Room for the details tabs | ui, app | 061, 062, 066 |
| 072 Window icon | app, xtask | 073, 074 |
| 073 Tidy portable folder | xtask, app | 072, 074 |
| 074 Windows installer | xtask, CI | 073 |

Rules for this wave:

- Additive edits to `labels.rs`, `approved_words.txt`, `action.rs`, `model.rs`, `theme.rs`, `DESIGN.md` and `SPEC.md` are allowed in any of these tickets. Keep each change inside your own section or a new block so merges stay simple.
- Before you open the PR, and whenever it has a conflict, rebase on `main` and run the fast group again.
- Work test first: write the acceptance tests, see them fail for the right reason, then make them pass.

## Wave 10: UX revision 2 (December 2026)

The design owner adopted `docs/design/ux-revision.md` on 2026-12-15, and Belay Lab UI for the styling (section H) on 2026-12-15. Tickets 090 and 075 to 089 build it on top of the integration of wave 9 (`integration/ready-1`). These tickets may edit `DESIGN.md`, `docs/design/mock.html`, `docs/design/mock-revised.html` and `theme.rs` for their own part.

| Ticket | Depends on |
| --- | --- |
| 090 Adopt the Belay Lab UI tokens | Nothing. Lands first. |
| 075 Add the fit rule for labels and menus | Nothing. |
| 076 Fix the speed readout and menu | 075 for the menu width helper. |
| 077 Draw the tabs as a strip | 075. |
| 078 Move the settings to one panel | 075. |
| 079 Rename MEASURE to ANALYZE and move it to the top bar | 078 (both edit `top_bar.rs`). |
| 080 Add the fact strip | 079 for the shorter top bar layout. |
| 081 Show caution values in amber | 080. |
| 082 Record faults as events with ranges | Nothing. |
| 083 Show the alarm sidebar as a ranked record | 082. |
| 084 Revise the timeline | 082. 083 for the link test from the sidebar side. |
| 085 Caption the transport and the readout | 081 for the amber caption. |
| 086 Add IN and OUT points and the loop | 084 (the band layout). |
| 087 Analyze the range | 086, 079. |
| 088 Revise the meters and the loudness cells | 086 for the range part; the rest needs nothing. |
| 089 Clean live mode and the empty state | 085 and 088 (they change the same regions). |

Order:

- 090 lands first: it swaps the tokens to Belay Lab UI (revision section H) and changes no layout.
- 075 to 079 move no region and answer the operator's four complaints (speed box, hidden speeds, cut labels, settings that show only a value). They can ship together as one early build. 078 lands before 079, because both edit `top_bar.rs`.
- 080 and 081 add the fact strip and the caution color.
- 082 lands before 083 and 084. 084 lands before 086. 086 lands before 087 and the range part of 088. 089 is last.

Rules for this wave:

- Branch from `integration/ready-1` until it merges to `main`, then from `main`. Rebase on conflicts and run the fast group again.
- Work test first: write the acceptance tests, see them fail for the right reason, then make them pass.
- Where the revision leaves a question open (section G), follow its recommendation and say so in the PR.

## Wave 11: operator feedback batch (December 2026)

The operator tested a local build of wave 10 on 2026-12-16 and sent feedback. Tickets 091 to 119 answer it. Wave 11 branches from `integration/wave-11`. That branch is `spec/ux-revision-2` plus the six unmerged wave 9 PRs (056, 058, 059, 066, 073, 074), which are folded in. 066 is rebuilt on the wave 10 meters panel. Each area is one session, and tickets inside an area run in order.

| Ticket | Area | Depends on |
| --- | --- | --- |
| 091 Add the common codecs and containers | S1 | Nothing. |
| 092 Open still images | S1 | 091 (same deps rebuild). |
| 093 Allow the lut3d filter in the FFmpeg build | S1 | 092 (same deps rebuild). Decision is shared with 104. |
| 094 Route any channel to L, R, M or X in MONITOR | S2 | Nothing (066 is merged into the base). |
| 095 Add a meter ballistics setting | S2 | 094. |
| 096 Resize the meters by dragging | S2 | 094, 095 (same files). |
| 097 Show seven transport buttons | S3 | Nothing. |
| 098 Rework the speed control with a drag dial | S3 | 097. |
| 099 Make the timeline readable | S3 | 097, 098 (same band). |
| 100 Make scrubbing fast and quiet | S3 | 097 (transport files). |
| 101 Click the picture to pause, scroll to zoom | S4 | Nothing. |
| 102 Badge the alpha and switch KEY, FILL, SPLIT | S4 | 101. |
| 103 Add a minimal fullscreen mode | S4 | 101, 102. |
| 104 Load LUTs and built-in color transforms | S4 | 093 for the filter path. 101, 102, 103 for the picture files. |
| 105 Fix the top bar, the text and Escape | S5 | Nothing. |
| 106 Add the window model and the shortcuts panel | S5 | 105 (Escape rule for the panel). |
| 107 Show all metadata and find it by fuzzy match | S5 | 105 (shared shell). |
| 108 Fix the live modes and the live audio | S6 | 094 for the caption. |
| 109 Use one clock for every live time | S6 | 108 (same live files). |
| 110 Fix the live color | S6 | 108, 109 (same live files). |
| 111 Add the light theme | S5 | 105 (shell and settings). 090 is merged. |
| 112 Make the analyze graphs bigger and add audio over time | S3 | 087 is merged (analyze range). 099 (same timeline area). |
| 113 Add DeckLink input and output as an installable plugin | S8 | 108, 109, 105. |
| 114 Add caption support | S9 | 091 (decoders and demuxers; add only what its PR lacks). 105 and 111 for the settings panel. |
| 115 Pick and label audio tracks | S9 | 114 (language table, disposition, UNDEFINED caution). 094 (route model, `audio.rs`). |

| 116 Add the scopes in a drawer tab | S10 | 101, 104. |
| 117 Add loudness targets | S10 | 095, 112. |
| 118 Show the picture geometry and find the active picture | S10 | 101, 091. |
| 119 Test the layout at four display scales | S10 | Nothing. Best last. |
| 120 Open SRT, RTSP and RTMP streams | S11 | 091 (deps rebuild; rebase on it). 108, 109, 110 (live path and live clock). |
| 121 Open camera RAW photos | S11 | 091 (dav1d), 092 (still rules). Rebase on 093. |
| 122 Capture from AJA cards | S12 | 108, 109. 113 for the `LiveClock` seam and the frame path. |
| 123 Receive NDI sources | S12 | 113 (protocol, install, settings row). 108, 109, 105. |
| 124 Fix the play rules and the transport buttons | S13 | Nothing. |
| 125 Center the speed dial on zero | S13 | Nothing. |
| 126 Move the minimap off the picture and zoom by pinch | S13 | Nothing. |
| 127 Make the scrub and the backward play smooth | S13 | 124 (same player transport file). |
| 128 Show the live frame rate | S13 | Nothing. |
| 129 Add a master volume fader and reset the monitor patching | S13 | Nothing. |
| 130 Show where the picture ends | S13 | Nothing. Small edit in `shell.rs`, which 126 also edits. |
| 131 Tell a frame missing from the file from a frame the player dropped | S13 | 128, 129 (drop counters, `reset_meters`). |
| 132 Animate the theme change and the menus, fast | S13 | Nothing. Small edits in `theme.rs` and `DESIGN.md`, which 130 also edits. |
| 133 Smooth the fullscreen view and give it a button | S13 | 124, 126, 130, 132. |
| 134 Touch up the audio section | S13 | 129, 132, 133. |
| 135 Number keys jump through the file | S13 | 124, 126. |
| 136 Type a timecode for IN or OUT | S13 | Nothing open. |
| 137 Use a vertical rule as the separator | S13 | 131, 135, 136. |
| 138 Follow Belay Lab UI v0.2.3 colors and shadows | S13 | 132. |
| 139 Clear a channel's clip by clicking it | S13 | 129. Merges with 131 in `session.rs`. |
| 140 Put the fullscreen controls in the band and add the timeline | S13 | 133, 138. Shares `shell.rs` with 134. |
| 141 Zoom the analyze graphs and smooth their lines | S13 | 112. Separate files from 134 and 140. |
| 142 Start the meters tap without losing video frames | S13 | The review branch. Edits `mpv_player.rs` and `tap.rs`. |
| 143 Test the HAP variants and NotchLC | S14 | 091 (wide decoder build, format table). |
| 146 Find why file drops stop on Windows after a while | S15 | Nothing. |
| 147 Show the hardware decode hint only when the setting is off | S15 | Nothing. Shares `alarm_sidebar.rs` with 148. |
| 148 Keep audio NO SIGNAL on the meters only | S15 | Nothing. Shares `alarm_sidebar.rs` with 147. |
| 149 Decode NotchLC alpha, and say when a NotchLC file is too heavy to play live | S15 | 143, 147. |
| 150 Add a color mode to the scopes and make them readable in light mode | S16 | Nothing. |
| 151 Show more than one scope at once | S16 | 150. |
| 152 Let the operator move and resize the scope overlay in the window | S16 | 151. |
| 153 Count time in frames on the timeline and the graphs | S16 | Nothing. |
| 154 Show only the digits a timeline stamp needs | S16 | 153. |
| 155 Make backward play keep up | S17 | Nothing. |
| 156 Make entering and leaving fullscreen smooth | S17 | Nothing. Shares `video.rs` with 157. |
| 157 Render the picture only when mpv has a new frame, and read scopes without a stall | S17 | 156 (same file). |
| 158 Stop rebuilding the whole view model every frame | S17 | 147, 148, 153. |
| 159 Move the alpha controls off the picture, into the top bar | S16 | Nothing. |
| 160 Reset IN and OUT with an X beside each flag | S16 | 153, 154 (same file). |
| 161 Feed the GOP length to backward play | S18 | 155. |
| 162 Backward play from a decoded GOP | S18 | 161. |
| 163 Bring DESIGN.md up to the wave-12 UI | S18 | PR #156 merged. |
| 177 License the source as MIT and state what the packages must be | V1 | Nothing. |
| 164 Open media files from Finder and Explorer with Open With | V1 | 051, 052, 074 (the packages and the MSI). |
| 165 Replace the mode row with a channel strip | S19 | Nothing. |
| 166 Tidy the OPEN STREAM panel and list the URLs it takes | S19 | Nothing. |
| 167 List recent files and streams under OPEN | S19 | 166 (same panel file). |
| 168 Keep settings and LUTs in a portable data folder | S19 | 167 (same settings file). |
| 169 Open the window maximized | S19 | Nothing. |
| 170 Share one portable folder between Mac and PC | S19 | 168 (same settings file). |
| 169 List the captions in a CAPTIONS tab that follows play | S19 | 114. |
| 170 Replace the LOG TO 709 slots with the operator's LUTs | S19 | 168 (same LUT row and settings file). |
| 171 Move, dock, float and hide the panels | S20 | Nothing. Owns the shell and the settings panel while it is open. |

Areas: S1 deps and codecs (091 to 093), S2 meters (094 to 096), S3 transport, timeline and analyze graphs (097 to 100, 112), S4 picture (101 to 104), S5 app shell (105 to 107, 111), S6 live camera (108 to 110), S8 DeckLink plugin (113), S9 captions and audio tracks (114, 115; 114 first), S10 scopes, loudness targets, picture geometry and display scaling (116 to 119; the GUI is full, so no ticket adds a permanent bar, row or panel), S11 streams and photo RAW (120, 121; also no new permanent panel), S12 AJA and NDI input (122, 123; either first), S13 operator feedback batch 2 (124 to 140; all but 127 and 131 in parallel; 127 after 124, 131 after 128 and 129, 127 after 124), S14 HAP variants and NotchLC (143, after 091), S15 operator feedback of 2026-12-17 (146 to 149; 146 to 148 in parallel, 147 and 148 touch the same sidebar file, 149 after 147), S16 scopes, timeline time and picture controls (150 to 154, 159, 160; 159 in parallel with all; 160 after 154; 150, 151, 152 in order, 153 then 154, the two chains in parallel), S17 performance (155 to 158; 155 and 156 in parallel, 157 after 156, 158 last), S18 wave-12 follow-ups (161 to 163; 162 after 161, 163 in parallel with both), S7 folded-in packaging check (no ticket: watch the first CI run of 058, 073 and 074 on this branch and fix what it shows).

Rules for this wave:

- Branch from `integration/wave-11`. Open each PR against it. Do not merge into `main` or `integration/ready-1`.
- Edits to `labels.rs`, `approved_words.txt`, `action.rs`, `model.rs`, `theme.rs`, `DESIGN.md` and `SPEC.md` are allowed in any ticket. Keep each change inside your own block.
- Work test first: write the acceptance tests, see them fail for the right reason, then make them pass. One commit and one PR for each ticket.
- Push rarely. Each push runs paid macOS minutes. Only S1 adds the `long` label, once, at the end.
