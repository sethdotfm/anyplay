# AnyPlay v1 specification

Status: draft for build. Words in this document follow `GLOSSARY.md`. Decisions and their reasons are in `adr/`.

## 1. Purpose

An operator opens a recorded file or a camera and checks five things: audio is present, audio sounds right, the meters read correctly, the bitrate is as expected, and the colour tags are right. AnyPlay shows the values. The operator judges them.

Three constraints shape every section.

1. The app is light: a small package, low idle CPU, low RAM.
2. Open is cheap and close is complete. The operator can close a file one second after open, and nothing stays behind.
3. The operator has direct control. The app starts expensive work only when the operator asks.

## 2. Platforms and formats

| Item | v1 |
| --- | --- |
| macOS | 13 or later, Apple Silicon. Intel is built if the deps build allows it, and is not a release gate |
| Windows | 10 and 11, x64. CI builds and tests it. The GUI is unverified until a person runs it (section 14). AnyPlay needs an OpenGL 2 driver; a PC without one shows the message "ANYPLAY CANNOT OPEN THE WINDOW. THIS PC HAS NO OPENGL 2 DRIVER. INSTALL THE GRAPHICS DRIVER." |
| Decoders and demuxers | Every decoder, demuxer and parser that FFmpeg has built in, in software. Left out: hardware-only decoders, network protocols (only `file`, `pipe` and `udp` stay), devices (except the camera inputs below), encoders and muxers (only those for null, raw and PCM output), and anything that needs `--enable-nonfree`. AV1 decodes through dav1d, the one external library, because FFmpeg's own AV1 decoder needs a hardware decoder. `crates/probe/src/decoders.txt` and `demuxers.txt` list the build and a long test checks them against it |
| Common video | H.264, HEVC (8 and 10 bit), ProRes (all flavors), DNxHD, DNxHR, MPEG-2, MPEG-1, VP8, VP9, AV1, FFV1, HAP, CineForm, QuickTime Animation, JPEG 2000, Theora, Ut Video, HuffYUV, WMV, MPEG-4 Part 2 (Xvid, DivX), MS-MPEG4 v1 to v3, H.263, MJPEG, DV, uncompressed (rawvideo, v210, v210x, r210) |
| Common audio | PCM (WAV and BWF too), AAC, AC-3, E-AC-3, DTS, TrueHD, MLP, MP2, MP3, ALAC, FLAC, Opus, Vorbis, WMA, AMR, ADPCM |
| Still images | PNG, APNG, JPEG, TIFF, DPX, OpenEXR |
| Containers | MOV, MP4, MKV, WebM, MXF, AVI, ASF, IVF, MPEG-TS, MPEG-PS, Ogg, and the audio files WAV, MP3, FLAC, AAC, AC-3, E-AC-3 |
| Camera formats | Raw YUV and MJPEG from UVC devices |
| Signing | None. The Mac bundle is ad-hoc signed at build time |
| Distribution | A zip on the internal file share |

A file with a codec outside this list shows the error "CANNOT PLAY THIS FILE" with the codec name. The tabs still show the header probe. A video track that the build cannot decode gives this error when the header probe answers, even when the audio plays, so the file never plays sound over a blank picture. An audio track that the build cannot decode gives the same error, so the file never plays a picture with no sound and no fault. Cover art does not count.

The CANNOT PLAY THIS FILE check reads the decoder list of the build (`decoders.txt`), so it never refuses a codec that the build has. The OPEN FILE dialog filters come from the short format table in `crates/probe/src/formats.rs`, grouped as video, audio, container and still image; a test keeps the table inside the build lists. The wide build adds about 9.5 MB to the libraries (libavcodec 10.0 to 18.3 MB and libavformat 0.8 to 1.9 MB, Linux x86_64) and stays below the 45 MB limit of the deps. Nothing was dropped. Not tested for lack of a sample: image sequences, and decode-only formats that the reference ffmpeg cannot encode.

## 3. Session model

A window has at most one session. The session states are below.

| State | Meaning | What runs |
| --- | --- | --- |
| Empty | No source | No mpv core, no child process, no reader thread |
| Opening | Source selected, first frame not shown yet | mpv core, header probe (file mode) |
| Ready | First frame shown. Playback is stopped or playing | mpv core, audio tap reader, jobs if started |
| Failed | The source did not open or stopped working | Nothing. The error text stays until the next open or close |
| Closing | Release in progress | Release steps of section 10 |

Open on a window that already has a session closes that session first.

## 4. File mode

### 4.1 Open

The operator opens a file with OPEN, with a drop on the window, or with a path on the command line (`anyplay <path>`).

On open, AnyPlay does two things in parallel and nothing else.

1. It creates the mpv core and loads the file. Playback is stopped on the first frame. The setting "Play on open" changes this.
2. It runs the header probe: one `ffprobe -show_format -show_streams -show_chapters` call that writes JSON. The call has a read limit (`-probesize 5M -analyzeduration 1M`) and a 5 second timeout.

The picture does not wait for the header probe. If the probe fails or times out, playback continues and the fault strip shows "STATS NOT AVAILABLE".

AnyPlay sets the audio tap graph (section 6) at the first PlaybackRestart, after the first frame is drawn. The window reads mpv values from property events, never with a call that waits for the mpv core thread, because mpv rebuilds its audio chain for about 200 ms after the graph is set. No audio decode runs while playback is stopped on the first frame.

A still image (PNG, APNG, JPEG or TIFF) opens the same way. It has one frame, no audio and no duration. The picture shows at once and stays. The transport band turns off every button, the speed control and the scrub bar, and shows STILL in place of the timecode. The fact strip shows the format, the size and the color tags, and STILL in the duration cell; the rate, scan and bit rate cells show grey dashes. An APNG shows its first frame. A still never starts a job on open. The image demuxer reads a file by its extension, so a PNG with no extension does not open.

### 4.2 What open never does

Open never reads the whole file, never builds an index, never measures loudness, never draws a bitrate graph. Those are jobs (section 8).

### 4.3 Transport

| Control | Key | Action |
| --- | --- | --- |
| PLAY | Space, L | Play forward at 1x. Each more L press goes to 2x, 4x, 8x |
| STOP | Space, K | Stop on the current frame |
| PLAY BACKWARD | J | Shuttle backward by repeated seeks, with no audio. Each more J press goes to 2x, 4x, 8x |
| +1 FRAME | Right arrow | Frame step forward, with no audio |
| -1 FRAME | Left arrow | Frame step backward, with no audio |
| GO TO START | Home | Move the playhead to the first frame |
| GO TO END | End | Move the playhead to the last frame |
| Timeline | Drag or click | Scrub. Seeks are exact (frame-accurate), and the picture follows the drag |
| SPEED | Drag, click, double click | Set the speed from 0.25x to 4x (section 7.7). The core `speed` property applies it, and mpv corrects the audio pitch |
| IN | I | Set the IN point at the playhead (7.7) |
| OUT | O | Set the OUT point at the playhead |
| Clear the range | X | Send both points back to the ends of the file |
| LOOP | Shift+L, press | Turn the loop on or off. With a range set, PLAY loops from IN to OUT (7.7) |
| ALPHA VIEW | A | Go to the next alpha view: FILL, KEY, FILL + KEY. Only for a track with alpha (7.15) |

The range (IN and OUT) lives in the session and lasts until the file closes. It is not saved with the file, and the same file opens again with no range. If a new IN would be at or after OUT, OUT goes back to the end of the file. If a new OUT would be at or before IN, IN goes back to the start. With a range set the loop is on, and each new range starts with it on. PLAY then starts at IN when the playhead is outside the range, and at OUT the play goes back to IN (mpv `ab-loop-a` and `ab-loop-b`; an OUT at the end of the file loops at the end). With the loop off the play runs through OUT to the end of the file.

The transport band has six buttons, each a glyph over a caption: START (GO TO START), -1 FRAME, BACKWARD (PLAY BACKWARD), PLAY, +1 FRAME and END (GO TO END). PLAY reads STOP with a square glyph during a forward play, in the same box. L has a key and no button. The hover text of a button has its full label and its key.

Space toggles between PLAY and STOP. Slow shuttle (K held with J or L) is out of scope.

Forward shuttle above 1x keeps audio with pitch correction at 2x and has no audio at 4x and 8x. The meters show no level when audio is off.

A speed set with SPEED follows the same audio rule: audio up to 2x, no audio above 2x. During a play it changes the speed of that play; a negative speed (a drag that started during a backward play) keeps the play backward. While stopped it waits for the next PLAY or Space, and STOP keeps it. J and L keep their own steps: L goes to the next step above the set speed (0.5x to 1x, 1.5x to 2x), and from a stop L plays at 1x as the table says. A new file starts at 1x.

### 4.4 Timecode and frame number

The timeline shows both, in a large monospace readout.

- Timecode starts from the start timecode in the file. The probe looks for it in this order: the `timecode` tag of a timecode track, the `timecode` tag of the video track, the `timecode` tag of the container. If none exists, it is 00:00:00:00 and the readout caption reads TIMECODE NOT SET in the caution color (SPEC 7.7).
- Drop-frame applies when the tag has a semicolon before the frames and the frame rate is 29.97 or 59.94.
- The frame number is `round((playhead - first frame time) x frame rate)`. It is approximate and has "~" before it until a packet scan finishes. After the scan, the number comes from the scan and the mark goes away.
- If the header probe marks the file as variable frame rate, the timecode has the "~" mark too.

## 5. Live mode

### 5.1 Open

OPEN CAMERA opens the camera that the operator used last, or the first camera in the list, with its remembered mode and pairing. The picture area shows the camera at once, and the operator changes the camera, the mode or the audio input in the live input bar (section 7.11).

AnyPlay opens the camera through libmpv with the device URL (`av://avfoundation:<video>:<audio>` on macOS, `av://dshow:video=<name>:audio=<name>` on Windows). The spike confirms the exact form and whether to address a device by name or by index. The player uses mpv's low-latency profile with no cache.

### 5.2 Pairing

A camera usually has no audio of its own, and its sound arrives on a separate audio input. The AUDIO IN selector shows every audio input and the choice "NO AUDIO". On the first open of a camera, AnyPlay selects the audio input whose name contains the camera name, or "NO AUDIO" if none matches. The operator can change the choice. AnyPlay remembers the last pairing for each camera name in the settings file.

### 5.3 Differences from file mode

| Item | Live mode |
| --- | --- |
| Timeline, scrub, J/K/L, frame step | Not shown. The timeline band holds the live input bar |
| IN and OUT, LOOP | None. No range, no caps and no LOOP |
| Transport band | No transport buttons and no SPEED box. The readout block sits at the left: the caption TIME SINCE OPEN over the time since open as `HH:MM:SS`, with no frame field and no frame line |
| Jobs | Not available. The analyze slot of the top bar is empty |
| FILE, VIDEO and AUDIO tabs | Device names, mode, measured frame rate, pixel format, dropped frames |
| COLOR tab | Same readout. Cameras rarely set colour tags, so ASSUMED is common here and still shows |
| Meters | Same as file mode. Integrated loudness counts from open or from RESET |
| Picture timing | The picture runs on its own clock, and a late frame shows at once. The picture does not wait for the audio output, so a paired audio input cannot delay it, and a slow start does not stay as delay (section 11, live latency) |

### 5.4 Device loss and permission

If the camera stops (unplugged, or taken by another app), the session goes to Failed with "CAMERA DISCONNECTED". AnyPlay does not reconnect. The operator opens the camera again.

On macOS, when the system has not yet decided on camera or microphone access, OPEN CAMERA asks for it first. The live input bar then shows "ALLOW CAMERA ACCESS IN THE SYSTEM PROMPT" (or the microphone line) in place of the selectors. This wait has no deadline, because the operator reads the prompt. Close cancels it. After the operator allows access, the open runs with its normal deadline.

On macOS, if the system denies camera or microphone access, the session goes to Failed with "NO CAMERA PERMISSION" or "NO AUDIO INPUT PERMISSION" and one line that says where the system setting is.

### 5.5 Network streams

OPEN STREAM, the third choice under OPEN, shows a panel under the button: a URL field, the choices of the URL's protocol, the RECENT list, and an OPEN STREAM button. Esc or a press outside closes it. A URL that cannot open keeps the panel open with one line in the warning color that says why, for example "USE SRT, RTSP, RTMP OR RTMPS.".

| Protocol | URL | Choices in the panel |
| --- | --- | --- |
| SRT | `srt://host:port` calls a sender. `srt://:port` or `srt://0.0.0.0:port` listens for one. Query keys `mode`, `latency` (ms, default 120, at most 60000), `streamid`, `passphrase` | CALLER or LISTENER, LATENCY, STREAM ID, PASSPHRASE |
| RTSP | `rtsp://[user[:password]@]host[:port]/path`, port 554 | TCP (default) or UDP |
| RTMP, RTMPS | `rtmp://host[:port]/app/key` pulls from a server, port 1935 (RTMPS 443). `rtmp://0.0.0.0:port/app` or `?listen=1` waits for one publisher. RTMPS does not listen | PULL or LISTEN |

A stream is live mode (section 5.3), with these differences. The live input bar shows the URL and, at the right, CONNECTING, WAITING FOR SENDER (a listener with no sender: no deadline), or "NO SIGNAL · NEXT TRY IN n s" in the warning color. The FILE tab shows PROTOCOL, REMOTE ADDRESS and BIT RATE, and for SRT also ROUND TRIP, PACKET LOSS and RETRANSMITTED. The BIT RATE cell of the fact strip shows the rate with the protocol as its tag, and the caution tag LOSS while SRT lost packets in the last 10 s. No panel or bar is added for streams.

When the stream stops (the sender ends, the network drops, or no data comes for 5 s), the player is released as at close (section 10.2), a NO SIGNAL event opens in the alarm sidebar at the time of day, and AnyPlay connects again after 1 s, 2 s, 4 s, then every 8 s. The first new frame closes the event, so the sidebar and the timeline show the range of the dropout. A caller that cannot connect at all shows the same NO SIGNAL line and tries on the same steps. CLOSE stops the tries.

The SRT passphrase is never written to the settings file, a log or a crash report, and the panel masks it. The RECENT list (10 URLs, newest first) keeps each URL without its passphrase and without an RTSP or RTMP password. AnyPlay receives SRT itself through libsrt and hands mpv the transport stream through a stream callback, so mpv never sees the passphrase; the same receiver reads round trip, loss and retransmits. RTSP and RTMP open in mpv through FFmpeg, with TLS for RTMPS from the system (Secure Transport on macOS, Schannel on Windows). libsrt and the mbedTLS inside it add about 2.6 MB to the Windows package (libsrt.dll 2.2 MB, the stream parts of libavformat 0.4 MB).

## 6. Audio and meters

### 6.1 Channels

AnyPlay numbers every channel across all audio tracks from 1, in track order. The limit is 32 channels. If the file has more, the meters show the first 32 and the caution "MORE THAN 32 CHANNELS. n NOT SHOWN".

Both layouts are first-class: many mono tracks (MXF) and one multichannel track (MOV).

### 6.2 What each meter shows

For each channel:

- a sample peak bar with peak hold (2 seconds), fall rate 20 dB per second
- an RMS bar inside the peak bar (300 ms window)
- the highest sample peak since the last reset, as a number
- the NO SIGNAL and CLIP states (section 9)

For loudness (EBU R 128): momentary, short-term and integrated loudness in LUFS, and true peak in dBTP.

- The loudness source follows the monitor pair. If both channels of the pair are in one track with a stereo or surround layout, the source is that whole track, and the caption names the track.
- In every other case (mono tracks, a pair across two tracks, a track with no standard layout) the source is the monitor pair itself, and the caption names the two channels.
- Integrated loudness counts from the last seek, the last change of source, or the last RESET. The loudness scan gives the whole-file value in the AUDIO tab.
- With a range (section 4.3), integrated loudness and true peak count only audio between IN and OUT. They clear when a point moves and at each pass through IN, so at OUT the cells hold the values for one full pass of the range. During a pass they cover IN to the playhead. With the loop off, the cells keep the values of the pass after the play runs through OUT. A point move or a play across IN restarts the loudness stages (the sound drops for a moment). A seek or a loop wrap restarts them already.

The scale goes from 0 to -60 dBFS with marks at 0, -6, -12, -20, -30, -40 and -60, as in the design mock.

### 6.3 Monitor, solo and mute

- Each channel has one route: L (left output), R (right output), M (both outputs at equal gain) or X (off). The default is channel 1 on L and channel 2 on R, or channel 1 on M if there is one channel. Several channels can share a side, and they sum at equal gain. A marker under each meter shows the route, and a press on it moves it in the order L, R, M, X. The marker always shows the route that the audio uses. A plain pair (one channel on L and one on R, or one channel on M) is the monitor pair of the loudness source; any other mix is the "MONITOR MIX".
- Soloed channels play on both outputs at equal level and replace the monitor pair until the solo set is empty.
- Mute removes a channel from the outputs and does not change the meters.
- The operator does all three with the mode row (section 7.5).
- Solo, mute and pair changes do not reset the per-channel meters or the per-track loudness.

### 6.4 Meter source

The meters read from the audio tap inside mpv's audio path (ADR 0004). All audio tracks merge into one stream, a measuring stage writes sample peak and RMS for each channel and loudness for each qualifying track to a pipe, and a later stage builds the outputs from the monitor pair, solo and mute. Each value carries its time. AnyPlay shows a value when mpv's audio position reaches that time, so the meters match what the operator hears. No value between two screen frames is lost: a peak that falls between frames still moves the peak hold and the CLIP badge.

If mpv has no audio output device, playback continues with a null output, the meters work, and the fault strip shows the caution "NO AUDIO OUTPUT".

## 7. Screens and controls

`DESIGN.md` owns how the UI looks: colours, type, sizes, spacing and component states. `docs/design/mock.html` is the reference render, with the states `#main`, `#faulty`, `#range`, `#analyze`, `#progress`, `#live`, `#empty`, `#open`, `#speed`, `#settings`, `#output` and `#ch32`. `crates/ui/src/theme.rs` mirrors the DESIGN.md tokens, and the two files change together.

Revision 2 of the UI (`docs/design/ux-revision.md`, adopted 2026-12-15) is the target for this section and for 4.3, 4.4, 5.3, 6.2, 8 and 9. Tickets 075 to 089 change these sections one part at a time. Until a part lands, this section describes the build.

This section says what each region does. It does not repeat the values in DESIGN.md. If the two documents disagree about a look, DESIGN.md is right. If they disagree about behaviour, this section is right. Section 7.14 lists the known gaps.

### 7.1 Rules for every control

- Control sizes come from DESIGN.md. Anything that the operator uses during playback has the 48 or 64 size.
- Every control works with the pointer and has a key. Hover shows the key.
- A control acts on press and shows its new state in under 100 ms.
- Grey is the normal state. The accent (cyan) shows focus and items the operator selects to act on. Locations and values are neutral (selected tab, latched button). Yellow is a caution and red is a warning. Every yellow or red state also has a text label.
- Every number has a unit.
- The window repaints only on input or on a state change, so that the idle budget of section 11 holds.

### 7.2 Regions

| Region | Holds |
| --- | --- |
| Top bar | 48 px. OPEN, file or camera name, one-line summary, the analyze slot, SETTINGS, CLOSE |
| Fact strip | 48 px, full width, under the top bar. Eight cells of header facts. Section 7.9 |
| Alarm sidebar | A column between the left window edge and the picture, from the top bar down to the timeline band. Section 7.4 |
| Picture | The video, letterboxed and never stretched. The only overlays are ALPHA VIEW and the error text |
| Timeline band | File mode: the timeline. Live mode: the input bar |
| Transport band | Transport buttons, timecode readout, speed readout |
| Right column | Meters with the mode row, loudness cells, tabbed readouts |

In the Empty state the picture area shows OPEN FILE, OPEN CAMERA and one line of help. The other regions keep their place and show as disabled, so that the layout does not move on open.

The right column has a drag handle on its left edge. The operator drags it to set the column width, from 440 px to half the window, and the left column always keeps 800 px so the transport stays on one row. The default is 560 px (480 px at the 1280 px minimum window). A double click on the handle resets the default. The width saves to the settings file at the end of the drag and comes back at the next start. In the right column the loudness section stays one row; the tab area and the meter bars each have a minimum height (180 px of tab content, 120 px of bar), and the height left over is shared in equal parts between them.

### 7.3 Top bar

| Control | Action |
| --- | --- |
| OPEN | The button has a caret. It shows three choices, OPEN FILE (Cmd/Ctrl+O, the system file dialog), OPEN CAMERA (Cmd/Ctrl+Shift+O) and OPEN STREAM (section 5.5) |
| Name | File name, camera name, or the stream URL without its secrets. Hover shows the full path. No action |
| Summary | Container, duration and file size from the header probe. Empty until the probe returns |
| ANALYZE | A 280 px slot left of SETTINGS, in file mode only. The button has a caret and opens a menu with two rows: ANALYZE FILE with the file length at the right (timecode from zero, "00:02:00:00"), which starts the jobs of section 8, and ANALYZE RANGE with the length of IN to OUT at the right (the same format), which starts the same jobs over the range (section 8). The row is off with no range. Hover on ANALYZE FILE gives the help line "Reads the whole file. This can take a long time." Hover on ANALYZE RANGE gives "Reads the file from IN to OUT." During the jobs the slot shows a spinner, ANALYZE FILE or ANALYZE RANGE, the percentage and CANCEL, and keeps its width, so SETTINGS and CLOSE do not move. The slot is empty in live mode and in the Empty state |
| Notice | After the summary, a 12 px label in the caution color for 10 s. It says ONE FILE ONLY after a drop of several files. It is a notice about the drop and has no entry in the sidebar |
| SETTINGS | Opens the settings panel of section 7.12 under the button. A second press closes it. The button is latched while the panel is open |
| CLOSE (Cmd/Ctrl+W) | Closes the session. The window stays open in the Empty state |

### 7.4 Alarm sidebar

The alarm sidebar is a record of the cautions and warnings that happened in this session. Section 9 says which states have an entry. Where other sections say "fault strip" or "Strip", they mean this sidebar.

- The sidebar always holds its width, so the picture does not move when an alarm comes. With no alarm it shows one dark box, "NO ALARM".
- One entry for each kind and channel set (for example CLIP on CH 2). A repeat adds to the count and keeps the time of the first occurrence. Each occurrence keeps its own timeline mark. There is no "+n MORE". When the entries do not fit, the column scrolls.
- Order: warnings, then cautions. In a level, states of the whole file come first, then entries by the time of the first occurrence, earliest first.
- An entry has the level color bar on its left edge and up to five lines: the kind, the data (channel and highest peak, a source, or a frame count), the count ("3 TIMES, FIRST", only above one), the time of the first occurrence, and "TO" with the end of a range. A fault that is still active reads "FROM" with its start. Times are file timecode, or `HH:MM:SS.mmm` from zero when the file has none. A state of the whole file has no time line.
- A press on an entry with a time moves the playhead to the start of the first occurrence. A press on a state of the whole file opens the related tab.
- An entry stays until RESET or the next open. The meters show the present state, and the sidebar shows what happened.

### 7.5 Meters and the mode row

The mode row has SOLO, MUTE and MONITOR as one joined control at the left, and RESET as a separate button at the right end. SOLO, MUTE and MONITOR are modes, and one of them is always selected. SOLO is selected at open. The whole meter bar of a channel is the click target, and a press does the action of the selected mode.

| Mode | A press on a channel |
| --- | --- |
| SOLO | Toggles solo for the channel. More than one channel can be in the solo set |
| MUTE | Toggles mute for the channel |
| MONITOR | A press moves the route of the channel one step: L, R, M, X |

RESET is an action, not a mode. It clears the peak numbers, the clip lights, the fault marks for audio and the integrated loudness.

Number keys 1 to 9 and 0 do the mode action on channels 1 to 10.

Each bar is at most 40 px wide (`meter-bar-max`) and 2 px from the next, so two channels do not become two wide slabs. The scale column has "dBFS" under it, level with the channel numbers, and its labels do not touch at the 120 px minimum bar height. With more than 16 channels the numbers alternate between two lines. The track bracket sits 4 px under the numbers.

Each channel shows the items that DESIGN.md lists for a meter channel. Brackets group the channels of one track and name it, for example "TRACK 2 · 5.1". Mono tracks that are next to each other share one bracket, for example "TRACKS 1-16 · MONO".

When the file or the live input has no audio, the meter area shows "NO AUDIO" in grey secondary text, centred, with no bars. The mode row is disabled, the loudness cells show no value, and the fault strip shows nothing for it.

### 7.6 Loudness cells

Four cells in a 2 x 2 grid show momentary and short-term loudness (first row) and integrated loudness and true peak (second row) for one source. Each cell has its caption at the left and its value at the right, with the unit in a slot of its own so the value never touches the unit or the edge. Two caption lines are above the grid.

- Line 1 names the source: "LOUDNESS · CH 1+2" or "LOUDNESS · TRACK 2". The source follows the monitor pair (section 6.2).
- Line 2 names the span of INTEGRATED and TRUE PEAK: "INTEGRATED · FROM {t}" with no range, where {t} is the timecode of the last seek, reset or open, and "INTEGRATED · IN {a} TO OUT {b}" with a range. The times are Mono. With no audio, line 1 reads "LOUDNESS", line 2 is empty, and the cells show no value.

The loudness section is 128 px high. At the 440 px minimum column the longest line and the cells fit.

### 7.7 Timeline and transport

- A press or drag on the timeline scrubs.
- The playhead tag shows only during a scrub. It has the scrub timecode, and the frame number when it is known (with "~" when approximate), and it stays inside the band at both ends of the file. The playhead line stays at the true time. At rest the readout in the transport band gives the same number.
- While the pointer is over the timeline, a thin line and a tag show the timecode under the pointer. It is the play position's timecode moved by the frames between, so it follows drop-frame. Without a timecode or a frame rate it shows the time in the file as `HH:MM:SS.mmm`.
- The ruler has labelled major ticks and unlabelled minor ticks between them. Labels are the file timecode (`HH:MM:SS:FF`), or `HH:MM:SS` when the file has no timecode. The step leaves room for the widest label. The label at the end of the file always shows: where it would touch the label before it, that one is left out.
- The band has a strip above the 36 px track for the tags and the IN and OUT caps. LOOP (a compact button, 70 px wide) and a readout TO END take the right end of the band. TO END shows the time left with a minus sign (`HH:MM:SS:FF`, or `HH:MM:SS` without a frame rate). The elapsed time does not show in the band.
- IN and OUT: two caps in the strip above the track, with the text IN and OUT. The IN cap grows right of its point and the OUT cap left of it. With no range they rest at the two ends of the track in the disabled grey. With a range (either point set) the caps, a 2 px line at each point down through the track and a 2 px line along the top edge between them are the accent, because the range is selected to act on, and the track outside the range is darker (#1c1c1c). Marks and ruler labels stay visible outside the range.
  - Drag a cap: the point moves in steps of one frame, the picture follows as in a scrub, and the playhead returns to its place on release. A drag that ends at the far end of the file leaves no point there, the same as a double click, which sends the point back to its end. Hover text: "Drag to set IN. Press two times to reset." and the same for OUT.
  - A tag (hover or scrub) that would cover a cap hides that cap, so the strip never holds two things in one place.
  - LOOP is selected while the loop is on and disabled with no range. A press or Shift+L turns the loop off and on. Live mode has none of these.
- Fault marks show every fault event, 12 px high on the top edge of the track. A mark runs from the start to the end of its event and is never under 4 px wide; red draws over amber. The hover box over the band gives kind, data, and time or range for each mark under the pointer, warnings first. A press on a mark goes to its start.
- A mark and its sidebar entry (section 7.4) link through one hovered event: hover on a mark gives its entry the hover fill and a 1 px outline and scrolls it into view, and hover on an entry outlines its marks.
- The readout has three lines. The caption reads TIMECODE, TIMECODE · DF for drop-frame, or TIMECODE NOT SET in the caution color when the file has no timecode. Then the timecode, then FRAME with the frame number. An approximate frame number has "~" before it (section 4.4). The frame rate is in the fact strip. In live mode the caption reads TIME SINCE OPEN and the readout has no frame line.
- The transport buttons and keys are in section 4.3. The speed readout shows the shuttle speed.
- The speed readout is a button (SPEED, 104 x 64 px) at the right end of the transport band, with the caption over the value. The value has one format and one type size (Mono 20 px): a reserved sign column, one digit, a point, two decimals and the times sign, for example " 1.00x" and "-2.00x". Live mode has no SPEED button.
  - Press and drag left or right: the speed changes by 0.25x for each 12 px of travel, from 0.25x to 4x. The drag starts after 4 px of travel, so a press with less travel is a click. A drag that starts during a backward play keeps the sign, and right is faster.
  - Click: when the double-click time passes with no second press, a menu opens above the button as wide as the button, with six 40 px rows: 0.25x, 0.50x, 1.00x, 1.50x, 2.00x and 4.00x. The current speed is selected. A pick sets that speed; a press outside the menu, a press on SPEED or Esc closes it.
  - Double click: the speed goes to 1.00x and the menu does not open. egui reports the first click of a double click as a click, so the menu waits out the double-click time.
  - Hover text: "Drag to set the speed. Press two times to set 1.00x."
  - The band is 80 px high. The six buttons, the readout and SPEED fit at 1280 px with no gap that shrinks.

### 7.8 Tabs

Five tabs: FILE, VIDEO, AUDIO, COLOR, METADATA. They are a strip 40 px high with a 1 px divider under it. Each tab is as wide as its label plus 10 px each side, and the spare width is shared equally, so all five labels show in full down to the minimum right column of 440 px. The selected tab has white text and a 2 px white line on its bottom edge. In live mode FILE is disabled and the VIDEO tab shows. A value that the header probe cannot give shows "NOT IN HEADER". Values from ANALYZE FILE have the caption "ANALYZED". Values from ANALYZE RANGE have the caption "ANALYZED · IN 01:10:00:00 TO OUT 01:20:00:00", with the two file timecodes of the range that was read.

**FILE.** NAME (the full file name, wrapped and right-aligned when it is long), container, file size, duration, bit rate of the file, start timecode, reel name, creation time, encoder. The ANALYZE FILE button is not in this tab (section 7.3). After the packet scan: the bit rate graph (one value for each second, for each track), minimum, mean and maximum bit rate, keyframe interval (minimum, usual, maximum), and the exact frame count.

**VIDEO.** For each video track: codec, profile, level, frame size, display aspect, frame rate, frame rate type (CFR, or "VFR LIKELY" when the two header rates differ, or the measured fact after a packet scan), scan (progressive, or interlaced with field order), bit rate of the track, pixel format. Then decode (SOFTWARE, or HARDWARE with the decoder name) and dropped frames.

**AUDIO.** For each audio track: codec, sample rate, bit depth, channel count, layout, bit rate of the track. After the loudness scan: for each channel the whole-file sample peak and whether it has signal, and for each loudness source the integrated loudness, loudness range and true peak.

**COLOR.** One row for each value. Each row shows what the file says and, if the tag is not set, what the player used.

| Field | File value | Player value |
| --- | --- | --- |
| Primaries | tag or NOT SET | value used, with ASSUMED if the tag is not set |
| Transfer | tag or NOT SET | same rule |
| Matrix | tag or NOT SET | same rule |
| Range | tag or NOT SET | same rule |
| Pixel format | from track header | |
| Bit depth | from pixel format | |
| Chroma subsampling | from pixel format | |
| HDR mastering display (primaries, white point, minimum and maximum luminance) | track side data, or the first decoded frame | "NONE" |
| MaxCLL, MaxFALL | track side data, or the first decoded frame | "NONE" |
| Display | "TONE-MAPPED TO SDR" when the transfer is PQ or HLG. "DISPLAY CORRECTION ON" when the ICC setting is on | empty |

The file values come from the header probe. The player values come from mpv after the first frame, which the player decodes anyway. No extra decode runs for this tab.

**METADATA.** Every tag that ffprobe reports, as a tree grouped by container, track and chapter. A FIND field filters the tree by key or value as the operator types. COPY AS JSON puts the full ffprobe JSON on the clipboard. When FIND matches no tag, the tab shows "NO TAG FOUND". The fixed summary of the file is the FILE, VIDEO and AUDIO tabs, so this tab does not repeat it. Vendor binary metadata (camera maker blobs) is out of scope.

### 7.9 Fact strip

A strip of eight cells, 48 px high, under the top bar. A cell has a caption over a value. A tag sits at the right end of the caption row. The strip shows what the header probe gives, so the facts that decide accept or reject need no press.

| Cell | Value | Tags | A press opens |
| --- | --- | --- | --- |
| CODEC | Short name from a fixed table in `anyplay-probe`, at most 20 characters ("ProRes 422 HQ"). A codec not in the table shows its ffprobe name in capitals | ALPHA when the track has alpha (grey) | VIDEO |
| FRAME SIZE | "1920×1080" | | VIDEO |
| FRAME RATE | "25 fps" | VFR LIKELY or VFR (amber) | VIDEO |
| SCAN | PROGRESSIVE, or INTERLACED TFF or BFF | | VIDEO |
| COLOR | Primaries, range and SDR or HDR ("BT.709 LIMITED SDR") | ASSUMED when the player chose a value, HDR · TONE-MAPPED for PQ or HLG (amber) | COLOR |
| AUDIO | Channels of all tracks, sample rate and bit depth of the first track ("16 CH 48 kHz 24 bit"), or NO AUDIO | | AUDIO |
| DURATION | Timecode from zero ("00:02:00:00"), or HH:MM:SS.t when the header gives no frame rate | | FILE |
| BIT RATE | "184 Mb/s" | | FILE |

- A value that the header does not give shows "--" in the caution color. In live mode and in the Empty state no header exists, and "--" is grey. In the Empty state the cells are disabled.
- After ANALYZE FILE a cell shows the analyzed value (the VFR tag from the packet scan, and the mean bit rate when the header gives none). ANALYZE RANGE does not change the strip, because the strip describes the file.
- Widths at 1280: FRAME SIZE 112, FRAME RATE 192, SCAN 144, COLOR 208, AUDIO 184, DURATION 120, BIT RATE 104, and CODEC the rest. At wider windows the spare width goes to CODEC. A cell never cuts its value.
- The picture has no badges. The tags above are the only place that shows the color assumptions and the HDR state, besides the COLOR tab.

### 7.10 Drop overlay

While a file hovers over the window, an opaque overlay covers the window.

- If the window is Empty: one zone, "PLAY IN THIS WINDOW".
- If the window has a session: two equal zones. "PLAY IN THIS WINDOW" has the line "Closes the current file." and "OPEN NEW WINDOW" has the line "Keeps the current file open." The zone under the pointer has the selection style.

"OPEN NEW WINDOW" starts a second AnyPlay process with the path. The two windows share nothing (ADR 0007).

If the drop has more than one file, AnyPlay uses the first and the top bar shows the caution notice "ONE FILE ONLY" for 10 s. There is no playlist and AnyPlay registers no file associations.

### 7.11 Live input bar

In live mode the timeline band holds the LIVE tag and three selectors: VIDEO IN (camera), MODE (frame size and frame rate) and AUDIO IN (audio input, with the choice "NO AUDIO"). A change of any selector closes the session and opens it again with the new choice. The device lists are read when a selector opens. If there is no camera, VIDEO IN shows "NO CAMERA FOUND". A long device name wraps to a second line in its selector and is not cut.

- The MODE list holds only modes that open. A mode that only a compressed format offers is not in the list, because the raw capture of FFmpeg cannot open it. If no mode is known to open, the list keeps all of them. The list has no repeats, and 29.97 and 30 stay apart. The modes are grouped by aspect ratio, the group with the largest picture first. Inside a group the largest picture comes first, then the highest rate.
- A mode that fails to open shows "CANNOT OPEN" and the mode, for example "CANNOT OPEN 1920X1080 30 FPS", over the camera name. It never shows "CANNOT PLAY THIS FILE" or the player's own text.
- A video input that fails to open does not stop the audio input. The session opens the audio input alone, the meters and the loudness run, and the picture area shows the failure. If the audio input fails as well, the session is Failed. A camera that stops while it runs, and a denied permission, still end the whole session (section 5.4).
- Every time in live mode comes from one clock: the sidebar FROM and TO, the CLIP time, the TRUE PEAK time and the loudness FROM. The clock is the time of day on this computer, as `HH:MM:SS`, or the timecode of the source when the source carries one. It starts at the first frame. The readout at the left of the transport band still counts the time since open. The meters stamp frames with the stream time of the device, which is not the time since open, so every meter time goes through the clock before a panel shows it.
- The COLOR cell and the COLOR tab of a camera show the tags that the picture is read with. The camera's own value is NOT SET, and the value in use carries ASSUMED, because a camera rarely tags its frames. The value comes from mpv when it has decided one. Else the picture size decides it: BT.709 from 720 lines up, BT.601 below that, limited range. A frame in RGB (for example `bgr0`) has no matrix, so the MATRIX row shows RGB and the range is full. The channel order of an RGB frame is never changed. The tab also shows the pixel format.
- The meters of a live microphone read the level that arrives. A mono tone at -20 dBFS reads -20 dBFS peak, -20 dBTP true peak, and about -20 LUFS (the mono input plays on both outputs). The true peak is never more than 0.5 dB above the clip level.

### 7.12 Settings

One SETTINGS button in the top bar (section 7.3) opens one panel under it, 560 px wide and right-aligned to the button. The panel is the same at every window size. Esc, a press outside the panel, or a press on SETTINGS closes it. There is no settings sheet and no settings key.

The panel has one row for each setting. The name is at the left and its state is at the right, so the operator sees both without a press. The last line of the panel is the build: "AnyPlay 0.1.0 · a1b2c3d · 2026-12-01", with "UNKNOWN BUILD" in place of the commit and date for a build with no git (a source zip). The Empty state also shows the version under its line of help.

| Setting | Control | Default | Effect |
| --- | --- | --- | --- |
| Play on open | OFF and ON, two joined segments | Off | A file starts to play when it opens |
| Hardware decode | OFF and ON | Off | Uses `hwdec=auto-copy`. Applies at the next open. The row says so |
| Color correction | OFF and ON | Off | Uses the display ICC profile. When on, the COLOR tab says so |
| Audio output | A button with the device name and a caret | System device | Selects the output device |
| Alpha background | CHECKERBOARD, BLACK, WHITE and GRAY, four joined segments | Checkerboard | What shows behind transparent pixels. Applies to the picture at once |

- The chosen segment is latched (neutral fill, never the accent). A press on the other segment changes the setting and saves it at once. A press on the chosen segment does nothing. No setting waits for a device.
- A press on the AUDIO OUTPUT button reads the devices again and shows them in a list under the button. SYSTEM DEVICE is always the first row, so the list never opens empty. A long device name wraps to a second line, on the button and in the list, and the row grows. The name is not cut. A press on a row selects it and closes the list. Esc closes the list first, then the panel.

Settings live in one small file in the OS config directory. A change saves at once. A missing or damaged file gives the defaults.

### 7.13 Label vocabulary

Every label comes from this table, from the field names in section 7.8, or from section 9. One word has one meaning. UI text uses American spelling ("COLOR"), as ASD-STE100 does.

| Word | Meaning in AnyPlay | Not used for this |
| --- | --- | --- |
| OPEN | Start a session from a source | Load, import |
| CLOSE | End the session | Eject, unload, exit |
| PLAY | Move forward in time at a speed | Run, start |
| STOP | Hold on the current frame | Pause, halt |
| GO TO | Move the playhead to a named place. On a transport button the caption is the short form: START, END | Jump, skip, seek |
| ANALYZE | Start the jobs. ANALYZE FILE reads the whole file | Scan, measure, calculate |
| CANCEL | End the jobs or a sheet with no result | Stop, abort |
| RESET | Clear held values, or send a range point back to its end | Clear, zero |
| IN, OUT | The start and the end of the range | Start, end, A, B |
| LOOP | Play the range again and again | Repeat, cycle |
| FIND | Filter by typed text | Search, filter |
| SETTINGS | The panel that holds the settings | Options, preferences |
| ON, OFF | The two states of a switch | Enabled, disabled, yes, no |
| COPY | Put on the clipboard | Export |
| FILE | The source on disk | Clip, media |
| SOLO, MUTE, MONITOR | As in the glossary | |
| NO SIGNAL | A silent channel, or a network stream that stopped | Silent, dead, dropout |
| STREAM | A source that comes over the network (SRT, RTSP, RTMP) | Feed, link |
| CALLER, LISTENER | The SRT side that connects, and the side that waits | Client, server |
| PULL, LISTEN | RTMP: get from a server, or wait for one publisher | Play, push |
| PASSPHRASE | The SRT key text. Always masked | Password, key |
| CLIP | A sample peak at the clip level | Over. Never a file |
| NOT SET | The file has no value | Unknown, N/A |
| NOT IN HEADER | The header probe cannot give the value | N/A, unknown |
| ASSUMED | The player selected the value | Guessed, default |
| ANALYZED | The value comes from ANALYZE FILE | Exact, scanned, measured |
| ALPHA | The channel that gives the opacity of each pixel | Matte, transparency |
| FILL | The picture of a track with alpha, over the alpha background | Color, foreground |
| KEY | The alpha shown as grey: white is opaque, black is transparent | Matte, mask |

The word list in `crates/ui/approved_words.txt` starts from this table. A person with the ASD-STE100 dictionary reviews it once before release (Open question 8).

### 7.14 Gaps between this spec and the design

The design owner must settle these. Until then the build follows the "build as" column.

| Item | Gap | Build as |
| --- | --- | --- |
| OPEN with a session open | The mock shows one OPEN button | A two-choice menu, OPEN FILE and OPEN CAMERA |
| MODE selector | Not in the live input bar of the mock | A third selector between VIDEO IN and AUDIO IN |
| ANALYZE FILE in progress | No progress, CANCEL or result layout | Progress and CANCEL replace the ANALYZE button in the top bar slot. Results are readout rows and one graph in the FILE tab |
| Error text in the picture area | Not in the mock | Label style, centered, with the warning color and one line of reason |

### 7.15 Alpha view

A video track has alpha when the header probe gives a pixel format with an alpha plane (for example `yuva444p12le` from ProRes 4444). Then:

- The CODEC cell of the fact strip shows the tag "ALPHA" (7.9).
- The control ALPHA VIEW shows at the top right of the picture. Its text is the current view. A press, or the A key, goes to the next view. It is hidden for a track without alpha, for a picture with error text, and while the drop overlay or the fault list is open.

| View | Picture |
| --- | --- |
| FILL | The picture over the alpha background (7.12). The default |
| KEY | The alpha as grey: white where the pixel is opaque, black where it is transparent |
| FILL + KEY | The picture area splits into two equal halves. Fill on the left, key on the right, each letterboxed in its half |

The view stays until the window closes. It is not saved.

mpv draws a track with alpha with the alpha kept (`background=none`, premultiplied). The app's own GL pass draws the backdrop or the key, so a change of view or background needs no new open and no FFmpeg filter. Hardware decode can drop the alpha plane (VideoToolbox with ProRes 4444), so a track with alpha always decodes in software, whatever the hardware decode setting is.

## 8. Jobs

A job reads the whole file, or with ANALYZE RANGE only IN to OUT. ANALYZE FILE or ANALYZE RANGE in the top bar starts both jobs. They show one progress value as a percentage of file duration, CANCEL ends both, and close kills both. A job runs as a child process at low priority. Its results stay until close.

| Job | Tool | Gives |
| --- | --- | --- |
| Packet scan | ffprobe packet list, no decode | Bitrate graph (one value for each second, for each track), minimum, mean and maximum bitrate, keyframe interval (minimum, usual, maximum), exact frame count, exact frame numbers, CONSTANT or VARIABLE frame rate as a fact |
| Loudness scan | ffmpeg audio decode with the same measuring filters as the tap | For each channel: sample peak and whether it is silent for the whole file. For each qualifying track and for the monitor pair: integrated loudness, loudness range, true peak |

Rules:

- The two jobs run at the same time as two child processes. If one fails, the other continues.
- The loudness scan does not start if the file has no audio.
- The graph draws as results arrive. Clips that the loudness scan finds become fault marks on the timeline.
- Playback continues during a job. If the file is on a slow share, playback can stutter, and the operator can cancel.
- A job that fails shows "ANALYSIS FAILED" in the FILE tab with the tool's last error line.
- Jobs are not available in live mode.
- ANALYZE FILE on a file that already has results runs the jobs again and replaces the results.
- ANALYZE RANGE passes IN and OUT to the tools: `ffprobe -read_intervals START%END` for the packet scan and the input options `-ss START -t LENGTH` for ffmpeg, so only the range is read. A packet outside the range is not counted. IN is in file time. The packet scan adds the container start time, because ffprobe seeks in container time. The progress counts over the range length. A range has IN, OUT or both. A missing point is the start or the end of the file. The jobs do not start with no range.
- A range result gives the tabs the caption of section 7.8 and gives the timeline marks and the sidebar the faults that it found, in file time. It does not change the fact strip, and it does not give the exact frame times, so the "~" mark and the VFR fact stay as the header and the last ANALYZE FILE left them: one range cannot give the frame numbers of the whole file.

## 9. Abnormal states

Normal is grey. This table is the complete list of states that have amber or red. "Strip" says if the state has an annunciator in the fault strip.

| State and label | Level | Strip | Also shown | Trigger | Clears |
| --- | --- | --- | --- | --- | --- |
| CH n NO SIGNAL | Caution | Yes | Channel number | Sample peak below -90 dBFS for 2 s of playback | RESET (the meter shows the present level) |
| CH n CLIP | Warning | Yes | Clip light, fault mark | Sample peak at or above -0.1 dBFS | RESET |
| Level above true-peak limit | Caution | No | Amber bar segment, true peak cell | True peak above -1 dBTP (setting) | When level falls |
| TRUE PEAK | Warning | Yes | True peak cell | True peak above 0.0 dBTP | RESET |
| COLOR ASSUMED | Caution | Yes | NOT SET and ASSUMED in the COLOR tab, ASSUMED tag in the fact strip | A color tag is absent or "unspecified" | Never |
| HDR · TONE-MAPPED | Caution | No | Fact strip tag, COLOR tab | PQ or HLG transfer | Never |
| DROPPED FRAMES | Caution | Yes | VIDEO tab count, fault marks | Counter above 0 | RESET |
| VFR LIKELY, VFR | Caution | No | VIDEO tab, tag in the fact strip | Header rates differ, or packet scan result | Never |
| DECODE ERROR | Warning | Yes | Fault marks | mpv reports a decode error | Next open |
| CANNOT PLAY THIS FILE | Warning | Yes | Picture area, with the reason | mpv cannot load the file | Next open or close |
| FILE NOT FOUND, CANNOT READ FILE | Warning | Yes | Picture area | Open fails, or a read fails during playback (the share went away) | Next open or close |
| STATS NOT AVAILABLE | Caution | Yes | Tabs | Header probe failed or timed out | Next open |
| ANALYSIS FAILED | Warning | Yes | FILE tab, with the tool's last error line | A job exited with an error | Next ANALYZE FILE |
| CANNOT OPEN (mode) | Warning | Yes | Picture area, with the camera name | The camera mode does not open. The audio input keeps running | Next open |
| CAMERA DISCONNECTED | Warning | Yes | Picture area | Device stops | Next open |
| NO CAMERA PERMISSION, NO AUDIO INPUT PERMISSION | Warning | Yes | Picture area | System denied access | Next open |
| NO AUDIO OUTPUT | Caution | Yes | | No output device | Device returns |
| MORE THAN 32 CHANNELS | Caution | Yes | Meters | Channel count above 32 | Never |
| ONE FILE ONLY | Caution | No | Top bar notice after the summary | A drop had more than one file | Next open or 10 s |

The "~" mark on an approximate frame number is grey. It is not a fault.

### Caution values

A word that stands in place of a value, or that says the player supplied or doubts the value, shows in the caution color (`status-warn`) in the fact strip, the tabs and the readout caption. The words are NOT SET, NOT IN HEADER, STATS NOT AVAILABLE, TIMECODE NOT SET, ASSUMED, VFR LIKELY, VFR, TONE-MAPPED TO SDR, HDR · TONE-MAPPED and DISPLAY CORRECTION ON. One function in `crates/ui/src/caution.rs` holds the list. NONE, NO AUDIO, real values, the "~" mark and "--" in live mode or the Empty state keep their normal color. A caution value adds no entry to the alarm sidebar; only the states in the table above do.

### 9.1 Fault events

Five faults have a place in time: CH n CLIP, TRUE PEAK, CH n NO SIGNAL, DROPPED FRAMES and DECODE ERROR. Each one is an event with a kind, a level, its data, a start and an optional end. The sidebar and the timeline draw the same events.

- **Data.** The channels, the highest peak (dBFS for a clip, dBTP for a true peak) and a frame count. A true peak names the loudness source: the track, or the monitor pair.
- **Range.** Adjacent frames of one fault join into one event. A clip joins while each frame follows the last (the tap's frame counter) and ends at the first frame below -0.1 dBFS. A lost frame ends a range. NO SIGNAL starts where the silence began and ends at the first frame above -90 dBFS. Decode errors less than 0.5 s apart join. Dropped frames join until 1 s of playback passes with no new drop. A seek ends the open ranges of the meters.
- **Open range.** A fault that is still active has no end. TRUE PEAK stays open until RESET, because the tool reports a running maximum.
- **Time.** Seconds in the file's time base, the same value as the playhead. A panel prints it as file timecode, or as time from zero when the file has none.
- **Occurrences.** The view model also holds the events grouped by kind and channel set. Each group has a count, the first start and end, the highest peak and the total frames, in order of first start. The clips of ANALYZE FILE replace the live clips that overlap them (within 0.25 s on the same channel). RESET and the next open clear the events.

The sidebar (section 7.4) draws the occurrences. The timeline ranges that draw the events are separate work.

A file or live input with no audio is not a fault. The meter area shows the grey note "NO AUDIO" (section 7.5).

A read error during playback puts the session in Failed and runs the release steps, so the file handle is free even after an error.

### 9.1 Crash log

A crash shows nothing in the window: the process is gone. It leaves files that the operator can send with the report. The settings sheet has no control for this.

| OS | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\AnyPlay\crash` |
| macOS | `~/Library/Logs/AnyPlay` (Console shows it under Log Reports) |

- A Rust panic writes `crash-<time>-<pid>-<n>.log`: the message, the source location, a backtrace, the AnyPlay version, the OS and architecture, the thread and the name of the open file.
- On Windows, a native crash (for example in FFmpeg or libmpv code) writes a minidump `crash-<...>.dmp` and a `.log` with the exception code, the same header and the dump's name. The handler runs in the process (`SetUnhandledExceptionFilter` and `MiniDumpWriteDump`); it starts no child process. macOS writes its own `.ips` report for a native crash.
- Each mpv core writes `mpv-<pid>.log` to the same folder, at level `v` or more. A clean close deletes it, so the file is only there after a crash.
- The folder keeps the newest 10 `.log` files and the newest 10 `.dmp` files and deletes older ones.

## 10. Resource lifecycle

### 10.1 What a session owns

- one mpv core and its render context
- one tap pipe and one reader thread
- zero to two job child processes
- the header probe child process, for at most 5 seconds
- probe results and job results in memory

### 10.2 Release steps

Close, open-over, window close, device loss and read error all run the same steps in this order.

1. Kill every child process of the session and wait for each to exit.
2. Tell mpv to stop. Free the render context on the GL thread.
3. Destroy the mpv core. This closes the file handles and the write end of the tap pipe.
4. The reader thread sees end of stream and ends. Remove the pipe.
5. Drop probe and job results.

The UI shows the Empty state as soon as step 1 starts. Steps 3 and 4 run on a release thread so that a slow share cannot freeze the window. At window close, the process waits up to 2 seconds for the release thread, then exits.

### 10.3 Limits

| Item | Limit |
| --- | --- |
| Child processes after close | 0 within 200 ms |
| File handle on the media file | Released within 500 ms on a local disk. On Windows the file can be renamed or deleted after that time |
| Open handles | Back to the baseline of the Empty state, with a tolerance of 4 |
| RSS after close | Within 15 MB of the Empty baseline. No growth trend over 50 open and close cycles |
| Child processes if AnyPlay crashes | None stay. Windows uses a job object. On macOS each child writes to a pipe that AnyPlay holds, so the child ends on its next write |

The test `release_loop` (ticket 049) checks every row except the crash row, which has its own test in ticket 012.

## 11. Performance budgets

Reference machine: an M-series MacBook, local SSD. `cargo xtask bench` measures these (ticket 050). Windows numbers come from CI runners and are recorded, not gated.

| Item | Budget |
| --- | --- |
| Launch to window | 700 ms |
| Idle CPU, Empty state | Under 1% of one core. No repaint without input |
| CPU, stopped on a frame | Under 2% of one core |
| RSS, Empty state | 130 MB at the default window size on a Retina display. A bare eframe GL window of the same size measures 104 MB, of which 99 MB are window buffers (IOSurface). AnyPlay's own share is about 12 MB |
| RSS, 1080p H.264 playing with 16 channels | 300 MB |
| RSS, UHD HEVC 10-bit or UHD ProRes 422 HQ playing | 700 MB |
| Open to first frame, 1080p H.264, local | 500 ms |
| Open to first frame, UHD HEVC 10-bit or UHD ProRes 422 HQ, local | 1000 ms |
| Open to first frame, SMB share | 2000 ms. Measured by hand, not in CI |
| Header probe, local | 300 ms |
| Scrub, 1080p H.264 | New frame within 150 ms of pointer movement |
| Meter delay against sound | Under 50 ms |
| Live latency, camera to screen | 150 ms, target 100 ms, with or without a paired audio input. `cargo xtask bench` measures it with a stand-in camera that starts 500 ms before the first draw. The camera pointed at a stopwatch is a check by hand |
| Package size, unzipped | 60 MB target for each platform. CI fails above 80 MB |

The demuxer cache is limited to 64 MB forward and 16 MB back so that a 200 GB file costs the same RAM as a small one.

UHD 60 fps 10-bit HEVC with software decode can drop frames on the reference machine. This is allowed. The DROPPED FRAMES annunciator shows it, and the operator can turn on hardware decode. The spike records the measured frame drops.

## 12. Display of colour

- AnyPlay honours the colour tags of the file.
- If a tag is not set, mpv selects a value by its own rules (from resolution), and the COLOR tab shows that value with ASSUMED.
- The display ICC profile is not applied unless the operator turns the setting on.
- HDR (PQ or HLG) is tone-mapped to SDR, with the "HDR · TONE-MAPPED" tag in the COLOR cell of the fact strip. HDR output to an HDR display is out of scope.
- The picture is never stretched. Non-square pixels follow the aspect in the file.

## 13. Packaging

- macOS: `AnyPlay.app` with the binary, libmpv, the shared FFmpeg libraries, `ffprobe` and `ffmpeg` in the bundle. `Info.plist` has `NSCameraUsageDescription` and `NSMicrophoneUsageDescription`. The build signs the bundle ad hoc.
- Windows: a zip with one folder that holds only `AnyPlay.exe`, `runtime\` and `licenses\`. `runtime\` has `libmpv-2.dll`, the shared FFmpeg DLLs, `ffprobe.exe` and `ffmpeg.exe`; `licenses\` has the license texts, the third-party notices and `SOURCES.txt`.
- The Windows exe delay-loads `libmpv-2.dll`. Before the first libmpv call it adds `runtime\` to the DLL search and loads libmpv from there, so the FFmpeg DLLs resolve from the same folder. If a file is missing or does not load, AnyPlay shows a box that names the file and stops.
- AnyPlay finds `ffprobe` (and `ffmpeg` beside it) in this order: the setting, `ANYPLAY_FFPROBE`, `runtime\` beside the exe, beside the exe, `target/deps` of a dev checkout, `PATH`.
- Windows: an MSI (WiX Toolset v5) beside the zip that installs the same files, nothing more. It installs per user to `%LOCALAPPDATA%\Programs\AnyPlay` with no admin prompt by default; "all users" installs to `C:\Program Files\AnyPlay` and needs admin. It adds a Start menu shortcut, and a desktop shortcut only when the operator ticks it. A newer MSI replaces an older one (one fixed UpgradeCode). Uninstall removes every installed file and the shortcuts, and keeps the settings file (`%APPDATA%\AnyPlay`) and the crash logs (`%LOCALAPPDATA%\AnyPlay\crash`). The MSI is not signed. No file associations.
- There is one copy of FFmpeg in the package. libmpv, ffprobe and ffmpeg all link to the same shared libraries (ADR 0005).
- A binary that Terminal starts gets Terminal's camera permission. The packaged app must be checked on its own (ticket 054).

## 14. Test evidence

| Layer | What | Where it runs |
| --- | --- | --- |
| Unit | Parsers, timecode math, meter model, colour mapping, filter strings, device URLs | Fast group, macOS and Windows CI |
| UI | egui_kittest tests for each region, the drop overlay, the fault strip, the label word check, the theme against DESIGN.md | Fast group, macOS and Windows CI |
| Media | Header probe, jobs, player and tap against generated media. Loudness and true peak within 0.1 of ffmpeg's ebur128 values. Sine levels within 0.1 dB | Long group, macOS and Windows CI, with no window |
| Release | `release_loop`, 50 cycles | Long group, macOS and Windows CI |
| Window | Real window with the mpv picture, drop, keys | macOS, by `cargo xtask bench` and by hand. CI runs it on macOS if the runner gives a GL context |
| Packaged app | Camera and microphone permission, launch from Finder, size | By hand on macOS (ticket 054) |

Windows statement: the dev machine is a Mac. CI is the only Windows evidence, and CI runners have no GPU and no camera. On Windows, the logic, the player without a window, and the release loop are tested. The window, the mpv picture in the GL context, drag and drop, the named pipe under a real audio device, and cameras are unverified until a person runs the checklist in `docs/VERIFICATION.md` on a Windows PC.

Test media is generated by `cargo xtask gen-media` and is not in git (ADR 0010). The set: a sine at a known dBFS, 16 mono tracks with one silent, clipped audio, a 5.1 track, files with missing colour tags and with wrong colour tags, a VFR file, AVI, ProRes, 10-bit HEVC with HDR side data, MXF, drop-frame timecode, and a truncated file.

## 15. Out of scope for v1

- Pass or fail presets (v1.1). v1 shows values and the operator judges.
- A warning when container and bitstream colour tags differ, and manual override of matrix and range (v1.1).
- In, out, take and star metadata editing (v1.1, not designed).
- Linux.
- Code signing, notarisation, installers, auto-update.
- Playlists, file associations, recent files.
- Vendor binary metadata.
- HDR output, waveform monitor, vectorscope, histogram.
- Subtitles and captions.
- Codecs outside section 2 (AV1, MPEG-2 and others).
- Image sequences and network streams.
- Recording from a camera.
- Audio scrub and audio during backward play.
- More than one session in a window.

## 16. Open questions

Each line gives the assumption that the spec uses until someone answers.

1. Typical audio layouts. Assumed: both multi-mono MXF (up to 16 mono tracks) and multichannel MOV. Both are in the test media.
2. Heaviest file. Assumed: UHD 60 fps 10-bit HEVC and UHD ProRes 422 HQ on an M-series laptop. The budgets in section 11 use these.
3. Where files live. Assumed: local disk and SMB share, up to about 200 GB. SMB timing is measured by hand.
4. Windows tester. Unknown. Until someone is named, the Windows GUI is unverified and the release notes must say so.
5. Distribution. Assumed: a zip on the internal file share, no signing. macOS Gatekeeper will block a downloaded ad-hoc app until the operator clears the quarantine flag. The verification checklist gives the steps. Is that acceptable for operators?
6. Play on open. Assumed: off, so that a file never makes sound before the operator presses PLAY.
7. Settings location. Assumed: the OS config directory. If "portable" must mean that nothing is written outside the app folder, this changes.
8. STE review. Assumed: the label table in section 7.13 is enough for the build, and one person checks it against the ASD-STE100 dictionary before release. Who?
9. Design gaps. Section 7.14 lists seven places where this spec needs something that DESIGN.md and the mock do not show or define differently. Assumed: the "build as" column.
10. More than one file in a drop. Assumed: the first file opens and the others are ignored with a message.
11. NO SIGNAL and CLIP levels. Assumed: -90 dBFS for 2 seconds, and -0.1 dBFS. Confirm against house practice.
12. Cameras to support. Assumed: any UVC camera that gives raw YUV or MJPEG. Which models do operators use, and do any need a fixed mode?
13. Intel Mac. Assumed: built if cheap, not tested, not a release gate.
14. Audio codecs. Assumed: the list in section 2. Is anything else recorded in house (for example Dolby E)?
