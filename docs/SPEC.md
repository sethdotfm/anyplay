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
| Linux | Experimental, x64, for development and for UI tests by agents. It builds from source, runs on X11 (a Wayland desktop runs it through XWayland), and has no package, no cameras and no hardware decode. The pointer position during a file drag is not known there, so a drop on a window that has a file always opens a new window. CI builds it, runs the fast group and plays a clip with software OpenGL, and a failure there does not block a merge. `LINUX.md` has the commands |
| Decoders and demuxers | Every decoder, demuxer and parser that FFmpeg has built in, in software. Left out: hardware-only decoders, network protocols (only `file`, `pipe` and `udp` stay), devices (except the camera inputs below), encoders and muxers (only those for null, raw and PCM output), and anything that needs `--enable-nonfree`. AV1 decodes through dav1d, the one external library, because FFmpeg's own AV1 decoder needs a hardware decoder. `crates/probe/src/decoders.txt` and `demuxers.txt` list the build and a long test checks them against it |
| Common video | H.264, HEVC (8 and 10 bit), ProRes (all flavors), DNxHD, DNxHR, MPEG-2, MPEG-1, VP8, VP9, AV1, FFV1, HAP (HAP, HAP Alpha, HAP Q), NotchLC, CineForm, QuickTime Animation, JPEG 2000, Theora, Ut Video, HuffYUV, WMV, MPEG-4 Part 2 (Xvid, DivX), MS-MPEG4 v1 to v3, H.263, MJPEG, DV, uncompressed (rawvideo, v210, v210x, r210) |
| Common audio | PCM (WAV and BWF too), AAC, AC-3, E-AC-3, DTS, TrueHD, MLP, MP2, MP3, ALAC, FLAC, Opus, Vorbis, WMA, AMR, ADPCM |
| Still images | PNG, APNG, JPEG, TIFF, DPX, OpenEXR |
| Photos | Camera RAW through LibRaw: CR2, CR3, NEF, ARW, RAF, ORF, RW2, DNG, PEF, SRW and the other LibRaw formats. HEIC, HEIF and AVIF through libheif, which decodes with the HEVC and AV1 (dav1d) decoders of the FFmpeg build. Both libraries are LGPL and link dynamically. Only DNG, HEIC and AVIF are tested; the other RAW formats have no free sample |
| Containers | MOV, MP4, MKV, WebM, MXF, AVI, ASF, IVF, MPEG-TS, MPEG-PS, Ogg, and the audio files WAV, MP3, FLAC, AAC, AC-3, E-AC-3 |
| Camera formats | Raw YUV and MJPEG from UVC devices |
| Signing | None. The Mac bundle is ad-hoc signed at build time |
| Distribution | A zip on the internal file share. Windows also has an MSI beside the zip (section 13) |

A file with a codec outside this list shows the error "CANNOT PLAY THIS FILE" with the codec name. The tabs still show the header probe. A video track that the build cannot decode gives this error when the header probe answers, even when the audio plays, so the file never plays sound over a blank picture. An audio track that the build cannot decode gives the same error, so the file never plays a picture with no sound and no fault. Cover art does not count.

If mpv cannot start a decoder that the list has (the libraries next to the app differ from the build), the file fails the same way when mpv says so. A file that never shows a picture fails too, so the picture area never waits with no message (section 9). The CANNOT PLAY THIS FILE check reads the decoder list of the build (`decoders.txt`), so it never refuses a codec that the build has. The OPEN FILE dialog filters come from the short format table in `crates/probe/src/formats.rs`, grouped as video, audio, container and still image; a test keeps the table inside the build lists. The wide build adds about 9.5 MB to the libraries (libavcodec 10.0 to 18.3 MB and libavformat 0.8 to 1.9 MB, Linux x86_64) and stays below the 45 MB limit of the deps. Nothing was dropped. Not tested for lack of a sample: image sequences, and decode-only formats that the reference ffmpeg cannot encode.

NotchLC decodes on the CPU only: it has no hardware decoder, and HARDWARE DECODE does not help. The decoder uses frame threads (mpv's default). On the reference M1 Pro (8 cores), an 8K-wide 59.94 fps NotchLC file decodes at about 46 fps, so it cannot play at its rate there. When plain play at 1x stays below the file's rate, the PLAYER DROPPED FRAMES entry says DECODE IS SLOW with the measured rate (section 9). FFmpeg does not decode the alpha of some NotchLC files; when the decoder gives a picture with no alpha plane for a track that the header probe says has one, the picture shows opaque with the caution ALPHA NOT DECODED.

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

The operator can also right-click a file in Finder or Explorer and select Open With, then AnyPlay (section 13 and ADR 0014). An Empty window, which is also the window of a cold start, opens the file in place. A window in any other state sends the file to a new window, as OPEN NEW WINDOW does, so a file from Finder or Explorer never replaces what the operator has open.

On open, AnyPlay does two things in parallel and nothing else.

1. It creates the mpv core and loads the file. Playback is stopped on the first frame. The setting "Play on open" changes this.
2. It runs the header probe: one `ffprobe -show_format -show_streams -show_chapters` call that writes JSON. The call has a read limit (`-probesize 5M -analyzeduration 1M`) and a 5 second timeout.

When the header probe is back, a second small read can follow it, on its own thread: ffprobe reads the first picture of the video track and gives the color tags of the container and of the bitstream apart. It runs only when the two can disagree: an MP4, MOV, Matroska or MXF file with a codec that states color tags in its bitstream (H.264, HEVC, AV1, MPEG-4, ProRes, MPEG-2, VC-1; for VP9 the matrix and the range, for DNxHD the matrix). It decodes one packet, never the whole file, and has the same 5 second timeout. If it fails, nothing shows: AnyPlay then has no conflict to report.

The picture does not wait for the header probe. If the probe fails or times out, playback continues and the fault strip shows "STATS NOT AVAILABLE".

AnyPlay sets the audio tap graph (section 6) at the first PlaybackRestart, after the first frame is drawn. The window reads mpv values from property events, never with a call that waits for the mpv core thread, because mpv rebuilds its audio chain for about 200 ms after the graph is set. No audio decode runs while playback is stopped on the first frame.

A still image (PNG, APNG, JPEG or TIFF) opens the same way. It has one frame, no audio and no duration. The picture shows at once and stays. The transport band turns off every button, the speed control and the scrub bar, and shows STILL in place of the timecode. The fact strip shows the format, the size and the color tags, and STILL in the duration cell; the rate, scan and bit rate cells show grey dashes. An APNG shows its first frame. A still never starts a job on open. The image demuxer reads a file by its extension, so a PNG with no extension does not open.

A photo (a camera RAW file, HEIC, HEIF or AVIF) opens as a still. It does not run the header probe: a header read in LibRaw or libheif gives the facts, and a develop thread gives the picture to mpv. The develop is the default one: the as-shot white balance, the camera matrix to sRGB (Rec. 709 primaries), no auto brightness and no creative look. HEIC and AVIF keep the color tags of the file. A tag that is missing or unspecified comes from the ICC profile of the file, when that is a matrix profile with the sRGB or Display P3 primaries or the sRGB curve. Else the photo is read as sRGB and the COLOR cell shows ASSUMED. The FILE tab shows a PHOTO group: format, make, model, lens, ISO, shutter, aperture, focal length, capture time, raw size and bit depth, and NOT IN HEADER for a value that the file does not have. The METADATA tab shows the same values. A photo that the build cannot read fails with CANNOT PLAY THIS FILE and the format name.

### 4.2 What open never does

Open never reads the whole file, never builds an index, never measures loudness, never draws a bitrate graph. Those are jobs (section 8).

### 4.3 Transport

| Control | Key | Action |
| --- | --- | --- |
| FORWARD | L | Play forward at 1x. Each more press goes to 2x, 4x, 8x. During a backward play a press slows it (the J, K, L rule below). The button reads PLAY, with a play glyph, when nothing plays forward, and FORWARD during a forward play |
| PAUSE | Space, K | Hold on the current frame. Space while paused plays forward at 1x. K only pauses. The PAUSE button while paused reads STOP: it goes to the first frame (IN when the loop is on) and stays paused |
| GO TO FIRST FRAME | Return | Go to the first frame of the file, not IN. The play state and the speed stay: a forward play goes on from frame 1, a backward play reaches the start at once and holds there, and a pause stays paused. Return does nothing while a text field has the keyboard |
| GO TO 10% to 90% | 1 to 9 | Go to that tenth of the duration, to the nearest frame. 0 goes to the first frame, as Return does. The play state and the speed stay as they are. Live input does nothing. The keys do nothing while a text field has the keyboard |
| PLAY REVERSE | J | Shuttle backward with no audio, by the seek chain at once and from kept pictures where this file on this machine decodes fast enough (section 7.12, "Backward play from kept pictures"). Each more press goes to 2x, 4x, 8x. During a forward play a press slows it |
| +1 FRAME | Right arrow | Frame step forward, with no audio |
| -1 FRAME | Left arrow | Frame step backward, with no audio |
| GO TO START | Home | Move the playhead to the first frame |
| GO TO END | End | Move the playhead to the last frame |
| Timeline | Drag or click | Scrub. A click seeks exact (frame-accurate). While the pointer drags, the SCRUB setting picks the seek: SPEED (default) seeks to keyframes, QUALITY seeks exact. The release always does one exact seek to the frame under the pointer. Seeks go out at most every 16 ms. A seek that mpv still runs is not cut short by the next drag step: the newest step waits for it, older steps are dropped, and the release replaces a drag step at once (7.12). A key that follows a click starts from the place of the click, also when mpv has not reached it |
| SPEED | Click, hold or drag, double click | Set the speed from 0.25x to 4x with the presets or the dial (section 7.7). The core `speed` property applies it, and mpv corrects the audio pitch |
| IN | I | Set the IN point at the playhead (7.7) |
| OUT | O | Set the OUT point at the playhead |
| Clear the range | X | Send both points back to the ends of the file |
| LOOP | Shift+L, press | Turn the loop on or off. With a range set, PLAY loops from IN to OUT. With no range it loops the whole file (7.7) |
| NEXT AUDIO TRACK | T, AUDIO TRACK list | Pick the next audio track, ALL TRACKS after the last, then the first again (6.1). File mode with two or more audio tracks; nothing while ANALYZE runs or in live mode |
| FULLSCREEN | F, F11, Cmd+Ctrl+F (macOS), button | Go to fullscreen, or leave it. Escape also leaves it. The button is a fullscreen icon in the top bar next to SETTINGS, and at the right end of the fullscreen transport band to leave (7.1) |
| METERS | M, band button | Hide or show the meter overlay in fullscreen. In fullscreen the transport band has a METERS button (7.1) |
| PIN | band button | Keep the fullscreen transport band on. A pin icon, latched while pinned (7.1) |
| ALPHA VIEW | A | Go to the next alpha view: FILL, KEY, SPLIT. Only for a track with alpha. Works from anywhere, and in fullscreen a short notice names the new view (7.15) |
| SAFE FRAMES | G | Show or hide the safe-area guides (7.17) |
| FALSE COLOR | E, button | Show or hide false color on the picture (7.20) |
| PEAKING | P, button | Show or hide focus peaking on the picture (7.20) |
| SCOPES OVERLAY | S, band button | Show or hide the scope overlay on the picture (7.16). In fullscreen the transport band has a SCOPES button, and the overlay floats like the meter overlay (7.1) |

In a text field only the Cmd/Ctrl keys go to the player. Another control that has the focus (after the Tab key) takes only Space, Return, Left arrow and Right arrow, and all other keys go to the player.

The range (IN and OUT) lives in the session and lasts until the file closes. It is not saved with the file, and the same file opens again with no range. If a new IN would be at or after OUT, OUT goes back to the end of the file. If a new OUT would be at or before IN, IN goes back to the start. With a range set the loop is on, and each new range starts with it on. PLAY then starts at IN when the playhead is outside the range, and at OUT the play goes back to IN (mpv `ab-loop-a` and `ab-loop-b`; an OUT at the end of the file loops at the end). With the loop off the play runs through OUT to the end of the file.

The transport band has seven buttons, each a glyph over a caption: START (GO TO START), -1 FRAME, REVERSE (PLAY REVERSE), PAUSE, FORWARD (PLAY FORWARD), +1 FRAME and END (GO TO END). PAUSE reads STOP with a square while paused: a press then goes to the first frame (IN with a range). K only pauses. REVERSE is selected during a backward play and FORWARD during a forward play. The hover text of a button has its full label and its key. All seven fit at 1280 px beside SPEED.

The J, K, L rule: a press of the key for the direction of the play goes one step faster (1x, 2x, 4x, 8x). A press of the other key goes one step slower (4x, 2x, 1x), then stops, then the next press plays in its own direction at 1x. The buttons REVERSE and FORWARD follow the same rule as J and L.

PLAY, or FORWARD, on the last frame while stopped goes to the first frame and plays (to IN when the loop is on). Space toggles between PAUSE and play forward at 1x. A file of one frame does not play: PLAY and PLAY REVERSE leave it paused. Slow shuttle (K held with J or L) is out of scope.

Forward shuttle above 1x keeps audio with pitch correction at 2x and has no audio at 4x and 8x. The meters show no level when audio is off.

A speed set with SPEED follows the same audio rule: audio up to 2x, no audio above 2x. During a play it changes the speed of that play; a negative speed (a drag that started during a backward play) keeps the play backward. While stopped it waits for the next FORWARD or Space, and PAUSE keeps it. J and L keep their own steps: L goes to the next step above the set speed (0.5x to 1x, 1.5x to 2x), and from a stop L plays at 1x as the table says. The other key goes to the next step below the set speed. A new file starts at 1x.

### 4.4 Timecode and frame number

The timeline shows both, in a large monospace readout.

- Timecode starts from the start timecode in the file. The probe looks for it in this order: the `timecode` tag of a timecode track, the `timecode` tag of the video track, the `timecode` tag of the container. If none exists, it is 00:00:00:00 and the readout caption reads TIMECODE NOT SET in the caution color (SPEC 7.7).
- Drop-frame applies when the tag has a semicolon before the frames and the frame rate is 29.97 or 59.94.
- The frame rate is the average rate of the file. When the average is not a whole rate or a /1001 rate, and the base rate in the header is within 1% of it, the frame rate is the base rate: lost frames or a coarse clock lower or raise the average, and the timecode must not follow them.
- The frame number is `round((playhead - first frame time) x frame rate)`. The first frame time comes from the header probe, so a picture that starts after the sound still starts at frame 0. The probe does not see a picture that starts more than 1 s late in Matroska or MPEG-TS: there the time of the first frame on screen counts. The number is approximate and has "~" before it until a packet scan finishes. After the scan, the number comes from the scan and the mark goes away.
- If the header probe marks the file as variable frame rate, the timecode has the "~" mark too.

## 5. Live mode

### 5.1 Open

OPEN CAMERA opens the CAMERA panel (section 7.11). The panel starts on the source that the operator used last, or the first one that can open, with its default mode and pairing, and with the focus on OPEN: Enter opens it. The picture area shows the camera at once. `--camera` on the command line opens without the panel, with the same defaults.

AnyPlay opens the camera through libmpv with the device URL (`av://avfoundation:<video>:<audio>` on macOS, `av://dshow:video=<name>:audio=<name>` on Windows). The spike confirms the exact form and whether to address a device by name or by index. The player uses mpv's low-latency profile with no cache.

macOS addresses a device by its place in the device list, and that place moves when another device comes or goes. So after a press of OPEN or APPLY in the CAMERA panel, after an answer to the system prompt, and before the audio input runs alone, AnyPlay reads the device lists again, finds the camera and the audio input by their unique ids, and then opens them. The window does not wait for this list, and close cancels the open. If the camera or its audio input is gone, or the list cannot be read, the session goes to Failed with "CAMERA DISCONNECTED".

### 5.2 Pairing

A camera usually has no audio of its own, and its sound arrives on a separate audio input. AUDIO IN in the CAMERA panel shows every audio input and the choice "NO AUDIO". On the first open of a camera, AnyPlay selects the audio input whose name contains the camera name, or "NO AUDIO" if none matches. The operator can change the choice. AnyPlay remembers the last pairing for each camera name in the settings file. While the paired input is not in the list, AUDIO IN shows WAS with its name, and an open with what stands in for it keeps the pairing.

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
| Settings | AUDIO OUTPUT, HARDWARE DECODE and the LUT work as in file mode. The low-latency options stay in force |
| Picture timing | The picture runs on its own clock, and a late frame shows at once. The picture does not wait for the audio output, so a paired audio input cannot delay it, and a slow start does not stay as delay (section 11, live latency) |

### 5.4 Device loss and permission

If the camera stops (unplugged, or taken by another app), the session goes to Failed with "CAMERA DISCONNECTED". AnyPlay does not reconnect. The operator opens the camera again.

On macOS, when the system has not yet decided on camera or microphone access, the open asks for it first. The CAMERA panel closes, and the live input bar then shows "ALLOW CAMERA ACCESS IN THE SYSTEM PROMPT" (or the microphone line) in place of the selectors. This wait has no deadline, because the operator reads the prompt. Close cancels it. After the operator allows access, the open runs with its normal deadline.

On macOS, if the system denies camera or microphone access, the session goes to Failed with "NO CAMERA PERMISSION" or "NO AUDIO INPUT PERMISSION" and one line that says where the system setting is.

### 5.5 DeckLink

DeckLink input and output come from a separate helper program, `anyplay-decklink`, that the operator installs from the settings (ADR 0013). AnyPlay never links the Blackmagic SDK and never ships the Blackmagic Desktop Video driver.

- **Install.** INSTALL DECKLINK PLUGIN is OFF by default. Nothing downloads until the operator sets it ON. ON downloads the helper for this platform from a release of `sethdotfm/anyplay` over HTTPS, checks its SHA-256 against the value in the release, and installs it in the per-user app data folder. A wrong checksum, or a failed download, installs nothing and shows FAILED with the reason. OFF removes the helper.
- **Row states.** NOT INSTALLED, INSTALLING (with a spinner), INSTALLED with the version, FAILED with the reason in plain words, and NOT AVAILABLE while no helper is published for this build: the switch then stays OFF and takes no press, and a line says "No plugin is available to install in this build." Under the row, a help line says what the plugin shows, and on its last line what to install first. In that line "Blackmagic Desktop Video" is an inline link at body text size that always shows and opens Blackmagic's download page; without Blackmagic Desktop Video the row also says "Blackmagic Desktop Video is not installed." The plugin rows are the last rows of SETTINGS.
- **Input.** Each card that can capture shows in the DEVICE list after the cameras. The pickers hold only the modes that the card reports. The embedded SDI audio of the card is one AUDIO IN choice, with its channel count. The live clock follows the RP 188 timecode of the SDI source when the source has one.
- **Output.** OUTPUT lists NO OUTPUT and each card output with its modes. Playback sends the picture and audio to the chosen output in sync. A card that can send key and fill does so for a file with alpha.
- **Helper process.** AnyPlay starts the helper through `anyplay-jobs`, so close ends it. The helper starts only after the operator opens a DeckLink input or output, or opens the CAMERA panel.
- **Latency.** The budget of section 11 applies to DeckLink input as it does to cameras.

### 5.6 AJA cards

AJA cards come from the AJA NTV2 SDK (`libajantv2`, MIT), which AnyPlay links in process (ticket 122). AnyPlay never ships the AJA driver. Without the driver the SDK sees no card, and OPEN CAMERA shows no AJA input and no message.

- Each SDI or HDMI input of a card is one entry in the DEVICE list, in the CARD group after the cameras: the card name, and `· IN n` when the card has more than one input. Its modes are the formats that the card reports, progressive before interlaced, sorted like camera modes.
- The embedded audio is an audio input with the same id, named `<input> · SDI AUDIO · <n> CH`.
- A card input is in the lists but cannot play yet. The CAMERA panel says CARD INPUT CANNOT PLAY YET and OPEN stays disabled. Its embedded audio pairs with it only, and the panel never starts on it.
- The RP 188 timecode of an SDI input is the live clock. An input without RP 188 keeps the clock of section 5.3.
- ST 2110 on KONA IP and Io IP cards needs a stream setup and is not part of v1.

### 5.7 NDI

NDI input comes from a separate helper program, `anyplay-ndi`, that the operator installs from the settings with INSTALL NDI PLUGIN (ADR 0013, NDI section). AnyPlay never links the NDI SDK and never ships the NDI runtime. The row shows "NDI® is a registered trademark of Vizrt NDI AB."

- **Sources.** Each NDI source on the network is one entry in the DEVICE list, in the NDI group after the cameras and cards, named by computer and source and sorted by name. Its audio is an audio input with the same id, so pairing picks it by default.
- **Open.** A press on a source selects it, and OPEN opens it (7.11), with no permission prompt. AUDIO IN takes the source's own audio or NO AUDIO, and no other input. A source is not remembered as the source used last, so the panel does not start on it. The list refreshes each second while the CAMERA panel is open.
- **Path.** AnyPlay reads the pictures and the audio from the helper's shared memory and gives them to mpv as a live stream, so the picture, the scopes, the LUT, the meters and the volume work as for a camera. A change of size, rate or channels opens the source again.
- **Behind.** When mpv is more than 0.25 s behind the source, AnyPlay drops all the pictures and the audio that wait and goes on with the newest, so a stall never leaves the source late for good. Pictures that the helper wrote over before AnyPlay read them are lost too, with their audio, and the audio after them stays with its picture. Every picture that a source sent and mpv did not get counts in PLAYER DROPPED FRAMES (section 9), with those that mpv dropped itself. That entry then has no HARDWARE DECODE advice, because the pictures arrive decoded. Pictures that are lost on the network or in the NDI runtime are not in the count: the helper does not report them.
- **Loss.** A source that sends nothing shows NO SIGNAL over the picture and as a warning, with no time limit, and the live input bar stays. Each loss after a first picture is one NO SIGNAL event. When the source returns, it plays again, also when it restarted under the same name or sends another size or rate. The times of the events before the loss keep their place. Without a picture for 3 s, AnyPlay shows NO SIGNAL itself, whatever the helper says.
- **Helper that stops.** A helper that crashes, or that says nothing for 8 s, is ended, and AnyPlay starts a new one after 1 s and asks for the same source. Until its first picture the state is NO SIGNAL. After three such stops in a row, each of a helper that worked for less than 10 s, the source ends with the reason. A helper works from its hello to its last answer, so the 8 s are not in that time. The source list starts its helper again 3 s after a stop, with the same limit of three. Then no new sources come until the operator closes the list and opens it again. No process, thread or shared memory stays behind.
- **Helper in place.** AnyPlay runs the helper in the plugin folder, or the file that the environment variable `ANYPLAY_NDI_HELPER` names.
- **Installer.** No helper is released yet, so the row shows NOT AVAILABLE with the line "No plugin is available to install yet.", and AnyPlay downloads nothing. With a release, ON gets version 1.1.0, which speaks protocol 1.1, from the releases of `sethdotfm/anyplay-ndi`. OFF removes only a helper that AnyPlay installed and that did not change since. A helper that the operator put there runs and shows INSTALLED with "This plugin is not from AnyPlay. AnyPlay cannot remove the file.", the switch takes no press, and an install never writes over it. A removal that fails shows FAILED with the reason.
- **Format.** An NDI source has no mode pickers: the sender sets size and rate, and the CAMERA panel shows them as facts. The fact strip shows `NDI` or `NDI HX`, the frame rate, INTERLACED when the source sends fields, and the bandwidth (`HIGHEST`, `LOWEST`). AnyPlay asks for the highest bandwidth.
- **Timecode.** The NDI timecode (100 ns ticks, often counted from 1970, so AnyPlay takes the time of day of it) becomes HH:MM:SS:FF at the source's rate, drop frame at 29.97 and 59.94, and is the live clock. The "no timecode" value keeps the clock of section 5.3.
- **No runtime.** In the help line, "NDI Tools" is an inline link at body text size that always shows and opens https://ndi.video/tools/. Without the NDI runtime, the row also says "The NDI runtime is not installed." The row has the same states, help line and NOT AVAILABLE rule as the DeckLink row.

### 5.8 Network streams

OPEN STREAM, the third choice under OPEN and the third button of the Empty state, shows a panel under the OPEN button: a URL field, the choices of the URL's protocol, the RECENT list, and an OPEN STREAM button. Each row has its name at the left, and every field and segment starts at one x. While the URL names no protocol, the panel lists the URL forms it takes, one line each, under the URL field: `srt://host:port` (CALLER), `srt://:port` (LISTENER), `rtsp://user:password@host/path`, `rtmp://host/app/key` and `rtmps://host/app/key`. Esc or a press outside closes it. A URL that cannot open keeps the panel open with one line in the warning color that says why, for example "USE SRT, RTSP, RTMP OR RTMPS.".

| Protocol | URL | Choices in the panel |
| --- | --- | --- |
| SRT | `srt://host:port` calls a sender. `srt://:port` or `srt://0.0.0.0:port` listens for one, and `srt://[::]:port` listens on IPv6 and IPv4. Query keys `mode`, `latency` (ms, default 120, at most 60000), `streamid`, `passphrase` | CALLER or LISTENER, LATENCY, STREAM ID, PASSPHRASE |
| RTSP | `rtsp://[user[:password]@]host[:port]/path`, port 554 | TCP (default) or UDP |
| RTMP, RTMPS | `rtmp://host[:port]/app/key` pulls from a server, port 1935 (RTMPS 443). `rtmp://0.0.0.0:port/app` or `?listen=1` waits for one publisher. RTMPS does not listen | PULL or LISTEN |

A stream is live mode (section 5.3), with these differences. The live input bar shows the URL and, at the right, CONNECTING, WAITING FOR SENDER (a listener with no sender: no deadline), or NO SIGNAL and NEXT TRY IN n s, split by a vertical rule, in the warning color. The FILE tab shows PROTOCOL, REMOTE ADDRESS and BIT RATE, and for SRT also ROUND TRIP, PACKET LOSS and RETRANSMITTED. The BIT RATE cell of the fact strip shows the rate, and the caution tag LOSS while SRT lost packets in the last 10 s. The cell has no room for the protocol beside its caption; the URL and the FILE tab show it. No panel or bar is added for streams.

The picture stays live when the window draws slowly or not at all: once it is more than 1 s behind the sound (or behind the newest data, for a stream with no sound), the player drops the late frames until it is live again. The sound plays on.

When the stream stops (the sender ends, the network drops, or no data comes for 5 s), the player is released as at close (section 10.2), a NO SIGNAL event opens in the alarm sidebar at the time of day, and AnyPlay connects again after 1 s, 2 s, 4 s, then every 8 s. The first new frame closes the event, so the sidebar and the timeline show the range of the dropout. A caller that cannot connect at all shows the same NO SIGNAL line and tries on the same steps. CLOSE stops the tries.

The SRT passphrase is never written to the settings file, a log or a crash report, and the panel masks it. The RECENT list (10 URLs, newest first) keeps each URL without its passphrase and without an RTSP or RTMP password. AnyPlay receives SRT itself through libsrt and hands mpv the transport stream through a stream callback, so mpv never sees the passphrase; the same receiver reads round trip, loss and retransmits. RTSP and RTMP open in mpv through FFmpeg, with TLS for RTMPS from the system (Secure Transport on macOS, Schannel on Windows). libsrt and the mbedTLS inside it add about 2.6 MB to the Windows package (libsrt.dll 2.2 MB, the stream parts of libavformat 0.4 MB).

## 6. Audio and meters

### 6.1 Channels

AnyPlay numbers every channel across all audio tracks from 1, in track order. The limit is 32 channels. If the file has more, the meters show the first 32 and the caution "MORE THAN 32 CHANNELS. n NOT SHOWN".

Both layouts are first-class: many mono tracks (MXF) and one multichannel track (MOV).

A track whose channel count is not known (some transport streams) has no meters and no channel numbers. The other tracks keep their track numbers.

**Active track.** One audio track, or ALL TRACKS, plays and is measured: the meters, the loudness cells, MONITOR and ANALYZE all follow it.

- At open: if every audio track is mono and there are two or more (the many-mono case), ALL TRACKS; else the first track with the `default` disposition flag, or the first track if none has it. ALL TRACKS exists only with two or more tracks and is the merge of every track, channels numbered across the tracks as above.
- With one track active its channels count from 1 (CH 1, CH 2), and only its channels can be routed. With ALL TRACKS a channel of any track can take any route.
- The operator picks it with the AUDIO TRACK control of the AUDIO tab (7.8), a press on a track heading there, or the T key, which goes to the next track and after ALL TRACKS to the first again. The control and the key work in file mode with two or more tracks. They are off while ANALYZE FILE or ANALYZE RANGE runs, with the hover text "STOP THE JOB TO CHANGE THE TRACK.": a job keeps one answer for one track. In live mode the control is disabled.
- A change restarts the tap with the new track list (mpv plays through `lavfi-complex`, so `aid` does not pick the sound; with no tap the change sets `aid`). The playhead, play or pause, speed and IN and OUT stay; while paused the player seeks to the same time so the meters fill at once. The meters reset as with RESET (peaks, holds, highest peaks, true peak, clip lights, silent channels), the routes go back to their default for the new channels, and mute and solo clear. Integrated loudness, true peak and loudness range count from the playhead; momentary and short-term show no value until 0.4 s and 3 s of playback fill their windows. Clip and no-signal events already raised stay in the alarm record.
- The choice lasts for the open file. It is not saved, and a new open picks the default again.

### 6.2 What each meter shows

For each channel:

- a sample peak bar with peak hold (2 seconds), fall rate 20 dB per second. The BALLISTICS setting (section 7.12) changes how the bar moves:
  - DIGITAL PEAK (default): instant rise, 20 dB per second fall.
  - VU (IEC 60268-17): reaches 99% of a steady level in 300 ms, and returns at the same rate.
  - PPM I (DIN 45406, IEC 60268-10 Type I): 10 ms integration time, falls 20 dB in 1.5 s.
  - PPM II (BBC and EBU, IEC 60268-10 Type IIb): 10 ms integration time, falls 24 dB in 2.8 s.
  - The ballistics shape the bar only. Peak hold, CLIP, TRUE PEAK and the highest peak stay sample-true, and the values that the analysis records do not change.
- an RMS bar inside the peak bar (300 ms window)
- the highest sample peak since the last reset, as a number
- the NO SIGNAL and CLIP states (section 9)

For loudness (EBU R 128): momentary, short-term and integrated loudness in LUFS, and true peak in dBTP.

- The loudness source follows the monitor pair. If both channels of the pair are in one track with a stereo or surround layout, the source is that whole track, and the caption names the track.
- In every other case (mono tracks, a pair across two tracks, a track with no standard layout) the source is the monitor pair itself, and the caption names the two channels.
- Records of an old position that arrive after a seek are dropped. When the timestamps of the audio jump forward by more than 1 s with no seek (a cut in a transport stream), the meters and the loudness go on at the new time after 0.3 s of sound (1 s in the first second after a seek). When they go back by 0.3 s or more (a sender that starts again in one connection), the same is true, with 1 s of sound in the first 2 s after a seek.
- Integrated loudness counts from the last seek, the last change of source, the last change of the active track (6.1), or the last RESET. Sound that mpv reads before the target of a seek does not count. A solo or a mute is not a change of source, a route change of the monitor mix is. The loudness scan gives the whole-file value in the AUDIO tab. The caption names the active track by its number in the file ("LOUDNESS · TRACK 2 · STEREO").
- With a range (section 4.3), integrated loudness and true peak count only audio between IN and OUT. They clear when a point moves and at each pass through IN, so at OUT the cells hold the values for one full pass of the range. During a pass they cover IN to the playhead. With the loop off, the cells keep the values of the pass after the play runs through OUT. A point move or a play across IN starts the count again, with no gap in the sound. A seek or a loop wrap does so too.

The scale goes from 0 to -60 dBFS with marks at 0, -6, -12, -20, -30, -40 and -60, as in the design mock.

**Loudness target.** The operator can pick a delivery target in SETTINGS (7.12). The default is NONE, and with NONE nothing in this section or in 7.6 changes.

| Target | Integrated | Tolerance | True peak limit |
| --- | --- | --- | --- |
| EBU R128 | -23 LUFS | 1 LU | -1 dBTP |
| ATSC A/85 | -24 LKFS | 2 LU | -2 dBTP |
| STREAMING -14 LUFS | -14 LUFS | 1 LU | -1 dBTP |
| STREAMING -16 LUFS | -16 LUFS | 1 LU | -1 dBTP |
| CUSTOM | set by the operator | set by the operator | set by the operator |

- A reading is compared as the cell shows it, with one decimal. An integrated value is in tolerance when it is within the tolerance of the target, edges included. A true peak is a caution only when it is above the limit.
- The meters draw the target and the limit as two lines across each bar, and as a tick of each in the scale column. A mark below -60 dBFS is not drawn. The limit of the target is the true peak limit of the meters, so the true peak events of section 9.1 use it.
- An integrated value outside the tolerance shows the caution NOT IN TARGET, and a true peak above the limit shows PEAK ABOVE LIMIT, both in amber with the value (7.6). For a file, NOT IN TARGET is also an event (9.1) from the start of the counted stretch to the end of the file, so it has a sidebar entry and a timeline mark.
- The audio-over-time plot of the analyze graphs draws the target, its two tolerance edges and the limit as reference lines.

### 6.3 Monitor, solo and mute

- Each channel has one route: L (left output), R (right output), M (both outputs at equal gain) or X (off). The default is channel 1 on L and channel 2 on R, or channel 1 on M if there is one channel. Several channels can share a side, and they sum at equal gain. The MONITOR button under each meter shows the route (blank for X), and a press on it moves it in the order L, R, M, X. The button always shows the route that the audio uses, and it changes on the next frame even when the file is paused. A plain pair (one channel on L and one on R, or one channel on M) is the monitor pair of the loudness source; any other mix is the "MONITOR MIX". One channel on M reads "CH 1 MONO", never "CH 1+1".
- Soloed channels play on both outputs at equal level and replace the monitor pair until the solo set is empty.
- Mute removes a channel from the outputs and does not change the meters.
- The operator does all three with the channel strip under the meters (section 7.5).
- Solo, mute and pair changes do not reset the per-channel meters or the per-track loudness.

### 6.4 Meter source

The meters read from the audio tap inside mpv's audio path (ADR 0004). All audio tracks merge into one stream, a measuring stage writes sample peak and RMS for each channel and loudness for each qualifying track to a UDP socket on the loopback address, and a later stage builds the outputs from the monitor pair, solo and mute. Each value carries its time. AnyPlay shows a value when mpv's audio position reaches that time, so the meters match what the operator hears. No value between two screen frames is lost: a peak that falls between frames still moves the peak hold and the CLIP badge. A pause and the end of the file keep the meters and the four loudness cells as they are. A seek while paused shows the levels of the new place. When the sound of a file ends before its picture, momentary loudness shows no value after 0.6 s and short-term loudness after 3.2 s, and the other two cells stay.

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
- A hidden window (minimized, or on macOS fully covered by another window) draws nothing and goes on with its work: the meters, the loudness, the faults, the jobs and the reconnects of a stream. With a file, a camera or a stream open it works about every 100 ms, and with nothing open only on an event.
- A click on the picture pauses a file, or plays it when it is paused, as Space does. It never stops at the first frame. A press that moves 8 px or more is a drag and does not pause. A camera has nothing to pause. A double click pauses and plays again, so the state stays as it was.
- The wheel zooms around the pointer from fit (1x) to 16x, about 10% for each notch. On a trackpad, a pinch zooms the same way, around the pointer and inside the same limits. While zoomed, a drag pans and stops at the edge of the picture. A double click, or Shift+0, goes back to fit.
- A minimap shows in the left column, at fit and while zoomed, under the alarm list, and never over the picture. The list gets shorter by the height of the minimap. The minimap shows the outline of the picture, a rectangle for the part that shows, and the zoom factor as text (for example 4.0×). A press or drag on the minimap moves the frame. The wheel and a pinch on the minimap zoom around the point of the picture under the pointer. A double click on it goes back to fit. If the column is too short to keep a list's height above the minimap, or in fullscreen (which has no column), the minimap shows only while zoomed, in the lower right corner of the picture area. In fullscreen that corner is above the place of the transport band.
- Fullscreen shows the picture and the transport band only. The band hides 2 s after the last pointer move and shows again on a move, and the pointer hides with it. The pointer stays while it is over the band or an overlay, or holds a press. PIN keeps the band, and while it is pinned the picture area ends at the band's top, so the band covers no video. At the band's right end are its controls, in two rows of 36 px buttons: METERS over SCOPES, and PIN (a pin icon, latched while pinned) over FULLSCREEN (the leave icon). The timeline (playhead, IN and OUT, scrub) takes the width between the timecode readout and these controls. It has no to-end readout there: the transport readout shows the time. Live mode has no timeline. All of it fits at 1280 px. The motion uses the menu tokens: on entry the surround goes from the window color to black while the band and the overlay fade and slide in from their edges, on leave the chrome fades back in, and the band and the overlay fade out and in instead of popping. A band that is fading out takes no input. The window minimum of 1280x720 does not apply in fullscreen.
- In fullscreen the meters float over the picture with no tabs and no loudness band. The overlay starts at the top left. The operator moves it by its top strip, which shows grip dots centered on the overlay's whole width. The overlay follows the pointer in the same frame, and when it is let go within 48 px of a corner it glides the last pixels into that corner. It stays above the transport band, so no corner is under the band. HIDE fades it out. M or the METERS button in the band brings it back. A grip on its bottom edge, at the side that faces the middle of the picture, sizes it: a drag toward the middle grows it, the overlay's own corner stays put and it keeps its snap, it is never smaller than its default size, which is already as compact as the meters for its channel count lay out, nor larger than the area above the band, and a double click on the grip goes back to the default size.
- The scope overlay (7.16) floats in fullscreen the same way, in the same frame: the overlay surface with its rim and soft shadow, the strip with grip dots, the drag, the corner snap with the glide, the resize grip, and HIDE. Its smallest size is 200 x 156 px for each scope that is on, side by side. S or the SCOPES button shows and hides it. It starts in the top left, or in the top right while the meters are there. The two overlays never share a corner: an overlay that would snap into the corner of the other shown one takes the next free corner clockwise, and when both show in one corner the scope moves on. A hidden overlay holds no corner and bins no frame.
- The area around the video in the windowed picture region is a mid-dark grey, and the video sits on it with no outline. Fullscreen keeps a black surround.
- Captions do not zoom or pan. They keep the place and size that they have at fit, also a cue with its own position (a patch of mpv, `deps/patches`).
- The zoom applies to the plain picture and to each alpha view. It goes back to fit when a file, a camera or a stream opens, also the same one again, and when it closes. A stream that reconnects keeps it. It is not saved.

### 7.2 Regions

A window opens maximized, not in fullscreen: the title bar and the macOS menu bar or the Windows taskbar stay. A new window opens the same way. Restore gives a 1440 x 900 window. A test, bench or CI run opens at 1440 x 900, so its captures and memory figures do not depend on the display.

| Region | Holds |
| --- | --- |
| Top bar | 48 px. OPEN, CLOSE (EXIT with nothing open), file or camera name, one-line summary, then at the right the caption selector (only for a file with caption tracks), ALPHA VIEW (only for a track with alpha), SETTINGS, and FULLSCREEN in the corner |
| Fact strip | 48 px, full width, under the top bar. Eight cells of header facts. Section 7.9 |
| Alarm sidebar | A column between the left window edge and the picture, from the fact strip down to PLAYBACK. Section 7.4 |
| Picture | The video, letterboxed and never stretched. The only overlays are the safe-area guides (7.17), the error text and the zoom minimap |
| Timeline band | The upper row of PLAYBACK. File mode: the timeline. Live mode: the input bar |
| Transport band | The lower row of PLAYBACK. Transport buttons, timecode readout, speed readout |
| Right column | Meters with the volume fader, the channel strip and RESET, loudness cells, tabbed readouts |

In the Empty state the picture area shows OPEN FILE, OPEN CAMERA, OPEN STREAM and one line of help. OPEN STREAM opens the panel of section 5.8 under the OPEN button. The other regions keep their place and show as disabled, so that the layout does not move on open.

The right column has a drag handle on its left edge. The operator drags it to set the column width, from 440 px to half the window, and the left column always keeps 800 px so the transport stays on one row. The default is 560 px (480 px at the 1280 px minimum window). A double click on the handle resets the default. The width saves to the settings file at the end of the drag and comes back at the next start. In the right column the loudness section stays one row; the tab area and the meter bars each have a minimum height (180 px of tab content, 120 px of bar), and the height left over is shared in equal parts between them.

A second drag handle sits on the divider under the meters. The operator drags it to give the meters more or less height. The bars keep at least 120 px and the tab content keeps at least 160 px when the operator drags. A double click on the handle returns to the equal share. The height saves to the settings file at the end of the drag and comes back at the next start. When the window changes size the saved height is clamped to the two minimums, and with no saved height the spare height is shared equally as before.

**Workspace.** The table is the default layout. The operator can change it (`docs/design/workspace-panels.md`). The parts that move are units: ALARMS, PLAYBACK (the timeline band and the transport band), METERS, LOUDNESS, the seven tabs of 7.8, and each of the four scopes of 7.16 once it leaves the SCOPES tab. The picture stays in the center, and the top bar and the fact strip stay in place.

- A unit docks on the left, top, right or bottom of the picture. Left and right stack their groups, and top and bottom put them side by side. PLAYBACK docks at the top or the bottom only, across the full width of the left column.
- PLAYBACK moves as one, with one grip in the left margin of the timeline band. The grip shows while the pointer is over either row. At the bottom the timeline is over the transport. At the top the transport is over the timeline, so the timeline is the row next to the picture at both places. What opens from the timeline band (the hover tag, the fault box, the IN and OUT field and the CAMERA panel of the live input bar) opens toward the picture: up at the bottom, down at the top. The speed dial stays inside the transport band.
- The operator drags a tab, or the grip of a unit with no tab strip. The grip is a set of dots that shows while the pointer is over the unit, and always in a floating window. An outline shows the area that the unit gets. The outer quarter of the picture docks the unit on that side. The middle of the picture, or a place outside the window, floats it. A tab strip takes it at that place, the middle of a group takes it as the last tab, and the ends of a group put it before or after. With no room for the smallest size of each unit the outline shows NO ROOM and the drop does nothing. Esc stops the drag. The drag works in every state, also with no file open. The pointer is a closed hand only while the drag is inside the window where it started.
- A scope starts in the SCOPES tab. The operator drags it out by its grip, to any dock target or to a window of its own, one scope to each. It goes back with a drop on the body of a SCOPES tab in front (the last quarter of that group still puts it after the group, and for a scope that is already out the first quarter puts it before), a press on its name in that tab, DOCK in SETTINGS, or the close of its window, and it is then on in the tab. A drop on a tab strip makes it a tab of that group. RESTORE DEFAULTS and a lost monitor also put it back and on. With no file open the scopes in the tab have no grip, because the tab is off.
- ALARMS and PLAYBACK always show in the main window. They cannot hide, float, or go behind a tab.
- A floating unit is an OS window of the same process, with the name of the unit and the file in its title. Every key of the player works while it has the focus, except that Cmd+W closes only that window. In a text field of that window only the Cmd/Ctrl keys go to the player; a text field in the main window does not stop the keys. A saved size above 8192 points is damage, and the window opens at its default size and place. Closing it docks the unit where it was. To dock it at another place, the operator drags its grip onto the main window, with the same outline, NO ROOM and Esc as a dock drag there. A release inside the floating window, over the middle of the picture, or outside the main window leaves it as it is. The title bar only moves the window and never docks it, so a window can sit over or beside the main window. There is no grip while the main window is in fullscreen. Closing the main window closes all of them. A unit whose window is on no monitor for 2 s docks again.
- A press on a fact, an alarm or a fault that shows a tab finds its unit wherever it is: a docked unit comes to the front, a floating window gets the focus, and a hidden unit docks again.
- In fullscreen the docked units do not show, and the floating windows stay. While METERS floats, the meter overlay is off and the METERS button is disabled.
- The edge between a side and the picture, and between two groups, is a drag handle. A double click on it goes back to the default size. A left column that holds only ALARMS has one width.
- The layout is saved at each change, for each computer (13.1). SETTINGS, WORKSPACE (7.12) also moves the units and restores the defaults.

### 7.3 Top bar

| Control | Action |
| --- | --- |
| OPEN | The button has a caret. It shows three choices, OPEN FILE (Cmd/Ctrl+O, the system file dialog), OPEN CAMERA (Cmd/Ctrl+Shift+O, the panel of section 7.11) and OPEN STREAM (section 5.8), then, under a horizontal rule, the eight newest recent files by name with FILE at the right and the five newest recent streams with STREAM at the right. The recent rows are link text. With no recent files or streams there is no rule. A recent file opens as a drop on this window does. A recent stream opens the OPEN STREAM panel with its URL filled, because the saved URL has no passphrase or password. The settings file keeps the 10 newest files that opened, as full paths; a file that opens again moves to the top |
| Name | File name, camera name, or the stream URL without its secrets. Hover shows the full path. No action |
| Summary | Container, duration and file size from the header probe. Empty until the probe returns |
| ANALYZE | The first control of the FILE tab (the drawer in the right column), in file mode only. The button has a caret and its label is centered in the part left of the caret. It opens a menu with two rows: ANALYZE FILE with the file length at the right (timecode from zero, "00:02:00:00"), which starts the jobs of section 8, and ANALYZE RANGE with the length of IN to OUT at the right (the same format), which starts the same jobs over the range (section 8). The row is off with no range. Hover on ANALYZE FILE gives the help line "Reads the whole file. This can take a long time." Hover on ANALYZE RANGE gives "Reads the file from IN to OUT." The ANALYZE button uses the warning color on hover. During the jobs the row shows a spinner, ANALYZE FILE or ANALYZE RANGE, the percentage and CANCEL, and keeps its height. The row is absent in live mode and in the Empty state. |
| Notice | After the summary, a 12 px label in the caution color for 10 s. It says ONE FILE ONLY after a drop of several files. It is a notice about the drop and has no entry in the sidebar. It says SETTINGS NOT SAVED when a save fails (section 9) |
| SETTINGS | Opens the settings panel of section 7.12 under the button. A second press closes it. The button is latched while the panel is open |
| CLOSE | Next to OPEN. With a session open it reads CLOSE, uses the warning color on hover, and closes the session. The window stays open in the Empty state. With nothing open it reads EXIT (Cmd/Ctrl+W), uses the error color on hover, and closes this window |

### 7.4 Alarm sidebar

The alarm sidebar is a record of the cautions and warnings that happened in this session. Section 9 says which states have an entry. Where other sections say "fault strip" or "Strip", they mean this sidebar.

- The sidebar always holds its width, so the picture does not move when an alarm comes. With no alarm it shows one dark box, "NO ALARM".
- One entry for each kind and channel set (for example CLIP on CH 2). A repeat adds to the count and keeps the time of the first occurrence. Each occurrence keeps its own timeline mark. There is no "+n MORE". When the entries do not fit, the column scrolls.
- Order: warnings, then cautions. In a level, states of the whole file come first, then entries by the time of the first occurrence, earliest first.
- An entry has the level color bar on its left edge and up to five lines: the kind, the data (channel and highest peak, a source, or a frame count), the count ("3 TIMES, FIRST", only above one), the time of the first occurrence, and "TO" with the end of a range. A fault that is still active reads "FROM" with its start. Times are file timecode, or `HH:MM:SS.mmm` from zero when the file has none. A state of the whole file has no time line.
- A press on an entry with a time moves the playhead to the start of the first occurrence. A press on a state of the whole file opens the related tab.
- An entry stays until RESET or the next open. The meters show the present state, and the sidebar shows what happened.

### 7.5 Meters and the channel strip

The band at the top of the meters has the volume fader. Under the bars is the channel strip, three rows of small square buttons as on a mixing console, one button for each channel in each row, centered under its bar. The rows have their names at the left, in the scale column. RESET is under these names, beside the track brackets. It is away from the fader because it does not reset the volume.

| Row | A press on a channel's button |
| --- | --- |
| SOLO | Toggles solo for the channel. More than one channel can be in the solo set. The button carries the channel number |
| MUTE | Toggles mute for the channel |
| MONITOR | Moves the route of the channel one step: L, R, M, X. The button shows L, R or M, and is blank for X (no route) |

A soloed or muted channel shows its SOLO or MUTE button latched. A muted channel also shows its bar at 35% and its number in the disabled color. A silent channel shows its number in amber. With more than 16 channels only the odd channels show a number, because two digits do not fit the button. Each button has hover text and an accessible name, for example "CH 14 SOLO".

RESET clears the peak numbers, the clip lights, the fault marks for audio, the integrated loudness and the true peak. It also puts the monitor patching back to the state at open: no channel is in the solo set or the mute set, and every route is at its default. It does not move the volume fader.

A press on the bar of a channel that shows a clip light resets that clip only: the light and its CH n CLIP alarm go. A press on a bar with no clip light does nothing. Shift with the press resets the clip light and the alarm of every channel, on any bar: it is the clip part of RESET, and it does not touch solo, mute, the routes, the loudness or the volume. The fault marks of the clips on the timeline stay until RESET. A channel with a clip light has hover text that says what the press does and that Shift does all.

The volume fader's range is OFF to 0 dB in whole dB, with no gain above 0 dB. It sets the volume of the player after the meter tap, so the meters and the loudness cells read the same at any fader value. It is for listening only: it starts at 0 dB at every launch, it is not saved, and live input uses the same fader. A camera, a stream, each reconnect of a stream and the audio input that runs alone all start at the value of the fader and with the BALLISTICS of the settings. The value shows in dB (`-12 dB`, or OFF at the left end). A double click on the fader goes back to 0 dB.

Alt+1 to Alt+9 and Alt+0 (Option on macOS) toggle solo on channels 1 to 10. The plain number keys jump through the file (section 4.3).

Each bar is at most 40 px wide (`meter-bar-max`) and 2 px from the next, so two channels do not become two wide slabs. The scale column has "dBFS" at its left on the bottom line, and its labels do not touch at the 120 px minimum bar height. The track bracket sits 4 px under the strip.

Each channel shows the items that DESIGN.md lists for a meter channel and the channel strip. Brackets group the channels of one track and name it, for example "TRACK 2 · 5.1". Mono tracks that are next to each other share one bracket, for example "TRACKS 1-16 · MONO". The meters show the active track (6.1): with one track active, its bracket keeps the track's number in the file.

When the file or the live input has no audio, the meter area shows "NO AUDIO" in grey secondary text, centred, with no bars and no strip. The fader and RESET are disabled, the loudness cells show no value, and the fault strip shows nothing for it.

### 7.6 Loudness cells

Four cells in a 2 x 2 grid show momentary and short-term loudness (first row) and integrated loudness and true peak (second row) for one source. Each cell has its caption at the left and its value at the right, with the unit in a slot of its own so the value never touches the unit or the edge. Two caption lines are above the grid.

- Line 1 names the source: "LOUDNESS · CH 1+2" or "LOUDNESS · TRACK 2". The source follows the monitor pair (section 6.2).
- Line 2 names the span of INTEGRATED and TRUE PEAK: "INTEGRATED · FROM {t}" with no range, where {t} is the timecode of the last seek, change of source, reset or open, and "INTEGRATED · IN {a} TO OUT {b}" with a range. The times are Mono. With no audio, line 1 reads "LOUDNESS", line 2 is empty, and the cells show no value.

With a loudness target (6.2), the right end of line 1 shows the target name and its integrated value (for example "EBU R128 · −23.0 LUFS") in muted text. When a reading is outside the target it shows the caution words in amber in place of the name, and the value of that cell is amber. The words stay clear of the source text down to the minimum column.

The loudness section is 128 px high. At the 440 px minimum column the longest line and the cells fit.

### 7.7 Timeline and transport

- A press or drag on the timeline scrubs.
- The playhead tag shows only during a scrub. It has the scrub timecode, and the frame number when it is known (with "~" when approximate), and it stays inside the band at both ends of the file. The playhead line stays at the true time. At rest the readout in the transport band gives the same number.
- Every time that the timeline and the graphs show for a file with a frame rate is a whole frame. Frame 0 is the first frame of the file. The timecode of frame `n` is the start timecode plus `n` frames (drop-frame aware, 00:00:00:00 after the last frame of a day), and it does not depend on the play position. The play position is the index of the shown frame: the player's frame number, or `round(time x rate)`, never a floor of a raw time.
- While the pointer is over the timeline, a thin line and a tag show the timecode under the pointer. It follows drop-frame. Without a timecode or a frame rate it shows the time in the file as `HH:MM:SS.mmm`.
- The hover tag is large (Mono 22 px) and floats over the picture by the band (7.2). The frame it names is the frame a click shows: the frame that holds the time, `floor(time x rate)` with a 1 ms lead, never a rounded value. After a click, the readouts show the target until the player reports the new position (at most 1 s).
- The ruler has labelled major ticks and unlabelled minor ticks between them. Each label has a small arrow that points at its tick; a label at the right edge sits left of its tick. Labels come from the file timecode, or from the time in the file when it has no timecode, and show only the digits they need. All labels on the ruler have one shape: the leading fields that are zero in every label are left out, and the first field that shows has no leading zero (a 13 s file reads `0:00`, `0:02` ... `0:12`; a 4 min file `0:00` ... `4:00`). Hours show only when a label passes an hour (`1:00:00`, `1:05:00`). Frames show only when the step is shorter than one second: as `S:FF` (seconds, colon, two-digit frames, for example `2:15`) when hours and minutes are zero in every label, else as the full `HH:MM:SS:FF`. The playhead tag, the hover tag, the IN and OUT field and the transport readout keep the full `HH:MM:SS:FF`, because they name one exact frame. For a file with a frame rate and a timecode, the steps are whole frame counts: whole timecode seconds and minutes (60 frames at 59.94 NDF), or a part of a second that is a whole frame count for a very short file. Each tick sits on the start of the frame whose timecode is a whole multiple of the step, so the label reads `:00` frames; where drop-frame skips that number, the tick is on the next frame (`00:01:00;02`). A file with no frame rate keeps whole seconds. The step leaves room for the widest label of the ruler as it is drawn. The last label always shows: where it would touch the label before it, that one is left out.
- The band has a strip above the 44 px track (60 px band) for the tags and the IN and OUT caps. The right end of the band shows the runtime of the file over the time left with a minus sign (`HH:MM:SS:FF`, or `HH:MM:SS` without a frame rate), both right-aligned so their digits line up. The elapsed time does not show in the band.
- IN and OUT: two caps in the strip above the track, with the text IN and OUT. The IN cap grows right of its point and the OUT cap left of it. With no range they rest at the two ends of the track in the disabled grey. With a range (either point set) the caps, a 2 px line at each point down through the track and a 2 px line along the top edge between them are the accent, because the range is selected to act on, and the track outside the range is darker (#1c1c1c). Marks and ruler labels stay visible outside the range.
  - Drag a cap: the point moves in steps of one frame, the picture follows as in a scrub, and the playhead returns to its place on release. A drag that ends at the far end of the file leaves no point there. Hover text: "Drag to set IN. Press to type a timecode." and the same for OUT.
  - Press a cap without a drag: a timecode field opens over the picture by the cap (7.2), filled with the point's timecode and fully selected, and it holds the keyboard, so the transport keys do nothing. It takes `HH:MM:SS:FF` (`;` before the frames for drop-frame; the file's rate and drop-frame setting decide the count), `SS:FF` and `MM:SS:FF` (the missing leading fields stay as in the point's current timecode), and frames from the start of the file as `+N` or `Nf`. In a file that crosses midnight, a timecode after midnight is in the second part of the file. A file with no frame rate or timecode takes `SS`, `MM:SS` or `HH:MM:SS`, with an optional `.mmm`. Return sets the point and closes the field. Escape (the top layer of the Escape order) or a press outside closes it with no change. A value that is not a timecode, or that names a number that drop-frame skips, shows NOT A TIMECODE. The other reasons are BEFORE FILE, PAST END, AFTER OUT (IN at or after OUT) and BEFORE IN (OUT at or before IN). The reason shows in amber next to the field and the field stays open. A value at the resting end of a point (the start for IN, the last frame for OUT) resets it, as a drag to that end does. The field opens at the press, with no wait for a second press, and a second press leaves it open: a press on a cap never resets.
  - A tag (hover or scrub) that would cover a cap hides that cap, so the strip never holds two things in one place.
  - A set point shows a small button with an X beside its cap, filled in the cap color; its fill changes under the pointer. IN's X is just right of the IN cap, OUT's X is just left of the OUT cap, so each X moves with its flag. When the two would meet between the caps, both go outside the caps, each on the side of its own cap; an X with no room there takes the next free place in the band. Its hit area is at least 24 x 24 px; the strip is 12 px, so the button is drawn 24 x 12 px and the hit area reaches into the top of the track, where the fault marks stay visible. A press on X resets that point. Hover text: RESET IN (Option+I) or RESET OUT (Option+O), with Alt for Option on Windows. The same holds in the window and in the fullscreen band. Option+I and Option+O do the same; X resets both. There are no separate RESET IN and RESET OUT buttons.
  - LOOP is in the transport row, right of SPEED. It is selected while the loop is on and works with no range (the whole file loops). A press or Shift+L turns the loop off and on. Live mode has none of these.
- Fault marks show every fault event, 12 px high on the top edge of the track. A mark runs from the start to the end of its event and is never under 4 px wide; red draws over amber. The hover box by the band (7.2) gives kind, data, and time or range for each mark under the pointer, warnings first. A press on a mark goes to its start.
- A mark and its sidebar entry (section 7.4) link through one hovered event: hover on a mark gives its entry the hover fill and a 1 px outline and scrolls it into view, and hover on an entry outlines its marks.
- The readout has three lines. The caption reads TIMECODE, TIMECODE · DF for drop-frame, or TIMECODE NOT SET in the caution color when the file has no timecode. Then the timecode, then FRAME with the frame number. An approximate frame number has "~" before it (section 4.4). The frame rate is in the fact strip. In live mode the caption reads TIME SINCE OPEN and the readout has no frame line.
- The transport buttons and keys are in section 4.3. The speed readout shows the shuttle speed.
- The speed readout is a button (SPEED, 104 x 64 px) at the right end of the transport band, with the caption over the value. The value has one format and one type size (Mono 20 px): one digit, a point, two decimals and the times sign, with a minus sign for backward, for example "1.00x" and "-2.00x". The visible text is centered in the button. Live mode has no SPEED button.
  - Click (a release under 260 ms and under 8 px of sideways travel): the speed goes to the next preset above it: 0.50x, 0.75x, 1.00x, 1.25x, 1.50x, 2.00x, 4.00x, and from 4.00x back to 0.50x. From a speed that is not in the list it goes to the next preset above. A backward play keeps its direction.
  - Hold for 260 ms, or move 8 px sideways: a dial opens over the transport band, never over the timeline. The dial is a shuttle ruler from -4x on the left through 0 in the center to 4x on the right, with a long tick and a label at each 0.50x (a minus sign for backward), a short tick at each 0.05x, and a thumb with its value. It is relative to the signed speed at the press: a sideways move of the ruler's width sweeps the whole ruler. Left of center is backward, right of center is forward. Within 0.03x of a quarter step the value snaps to it, otherwise it rounds to 0.01x. Within 0.03x of 0 the value is 0, and between that and 0.25x it is 0.25x in the direction of that side. The release sets the speed. A release at 0 holds the frame (PAUSE) and changes nothing else; if the player is already paused it does nothing. A hold or a drag that ends with the same speed changes nothing, and the release of a hold or drag never cycles the presets.
  - Double click: the speed goes to 1.00x. The first press of the double click acts as a click.
  - Hover text: "Press: next speed. Hold or drag: set the speed on a dial. Press two times: set 1.00x."
  - The band is 80 px high. The seven buttons, the readout and SPEED fit at 1280 px with no gap that shrinks.

### 7.8 Tabs

In the default workspace (7.2) seven tabs: FILE, VIDEO, AUDIO, COLOR, METADATA, SCOPES, CAPTIONS. They are a strip 40 px high with a 1 px divider under it. Each tab is as wide as its label plus 10 px each side, and the spare width is shared equally. In a narrow column the padding shrinks (to about 4 px at 440 px), so all seven labels show in full down to the minimum right column of 440 px. Section 7.19 gives the CAPTIONS tab. The selected tab has white text and a 2 px white line on its bottom edge. In live mode FILE is disabled and the VIDEO tab shows. A value that the header probe cannot give shows "NOT IN HEADER". Values from ANALYZE FILE have the caption "ANALYZED". Values from ANALYZE RANGE have the caption "ANALYZED · IN 01:10:00:00 TO OUT 01:20:00:00", with the two file timecodes of the range that was read. With audio the caption also names the active track that the run measured ("ANALYZED · TRACK 2", "ANALYZED · ALL TRACKS", "ANALYZED · TRACK 2 · IN 01:10:00:00 TO OUT 01:20:00:00"), and the results keep that name after a change of the active track.

**FILE.** NAME (the full file name, wrapped and right-aligned when it is long), container, file size, duration, bit rate of the file, start timecode, reel name, creation time, encoder. The ANALYZE button is the first control of this tab (section 7.3). After the packet scan: SMOOTH and the bit rate graph (one value for each second, for each track; section 8), minimum, mean and maximum bit rate, keyframe interval (minimum, usual, maximum), and the exact frame count.

For a photo, the FILE tab also has the PHOTO group: MAKE, MODEL, LENS, ISO, SHUTTER, APERTURE, FOCAL LENGTH, CAPTURE TIME, RAW SIZE (the sensor size before the develop) and BIT DEPTH (section 4.1).

**VIDEO.** For each video track: codec, profile, level, frame size, pixel aspect (SAR), display aspect (DAR), frame rate, frame rate type (CFR, or "VFR LIKELY" when the two header rates differ, or the measured fact after a packet scan), scan (progressive, or interlaced with field order), bit rate of the track, pixel format. After ANALYZE: the active picture and its bars (section 7.17). A CHECK row with ASPECT CONFLICT shows in amber when the header's DAR and the frame size with the SAR disagree by more than 1%. Then decode (SOFTWARE, or HARDWARE with the decoder name), then two rows for lost frames. FRAMES MISSING IN FILE is the count from the packet scan (NOT ANALYZED before ANALYZE FILE, in the caution color above 0). PLAYER DROPPED FRAMES is the count of frames that mpv dropped since the last RESET (always grey). The two counts never share a row, because the first is a reason to reject the file and the second is not. The CAPTIONS section (7.18) ends the tab for a file with caption tracks.

**AUDIO.** At the top, when the file has two or more audio tracks, the AUDIO TRACK row (36 px) with a 320 px button that shows the active track and a caret, and opens the list under it: one row for each track ("TRACK 2 · FRANCAIS · 2 CH") and ALL TRACKS at the end (6.1). Then one block for each audio track. Its heading is "TRACK 2 · FRANCAIS" (the title tag, else the English language name, else the number only); the active track's heading is latched, and a press on another heading picks that track. Rows: TITLE (only the `title` tag; `--` in grey without one, as MOV's `handler_name` is not a title), LANGUAGE ("eng · English" from the ISO 639 table; no tag, an empty tag or `und` is UNDEFINED in amber; a code not in the table shows the code and UNKNOWN CODE in amber), codec, sample rate, bit depth, channel count, layout, bit rate of the track, DEFAULT and FORCED (YES or NO, from the disposition). A run of 4 or more adjacent mono tracks with the same codec, sample rate, bit depth and language is one group, never reordered: its heading is "TRACKS 1 TO 16 · 16 x MONO PCM 24 bit 48 kHz" and it has one row for each track ("TRACK 5", "MONO · UNDEFINED"). A group of 8 or more starts closed, a press on its heading opens or closes it, and the active track's row shows also when it is closed. After the loudness scan, which runs on the active track: for each channel the whole-file sample peak and whether it has signal, and for each loudness source the integrated loudness, loudness range and true peak. SMOOTH and two graphs follow (section 8): the sample peak of each channel over time (dBFS) and the momentary loudness of each source over time (LUFS), one line each (section 8).

**COLOR.** One row for each value. The four color tags have two columns, FILE VALUE and VALUE IN USE, so a value that the player or the operator selected never reads as a fact of the file.

| Field | File value | Value in use |
| --- | --- | --- |
| Primaries | tag, NOT SET or CONFLICT | the value that the picture has, in a menu button. ASSUMED under it when the player selected it, OVERRIDE when the operator did |
| Transfer | tag, NOT SET or CONFLICT | same rule |
| Matrix | tag, NOT SET or CONFLICT | same rule |
| Range | tag, NOT SET or CONFLICT | same rule |
| Pixel format | from track header | |
| Bit depth | from pixel format | |
| Chroma subsampling | from pixel format | |
| HDR mastering display (primaries, white point, minimum and maximum luminance) | track side data, or the first decoded frame | "NONE" |
| MaxCLL, MaxFALL | track side data, or the first decoded frame | "NONE" |
| Display | "TONE-MAPPED TO SDR" when the transfer in use is PQ or HLG. | empty |

The file values come from the header probe. The values in use come from mpv after the first frame, which the player decodes anyway.

- **Conflict.** When the container and the bitstream (4.1) state different values for a tag, the file value is CONFLICT in the caution color, and two lines under it, CONTAINER and BITSTREAM, give both. A tag that only one of the two states is no conflict. The value in use says which one the picture has.
- **Override.** The button of the value in use opens a menu: AUTO, then the values that the operator can put over the tag. AUTO is the tag of the file, or the value that the player assumes. PRIMARIES has BT.709, BT.2020, DISPLAY P3 and DCI-P3. TRANSFER has BT.709, PQ and HLG. MATRIX has BT.709, BT.601, BT.2020 NC and YCGCO. RANGE has LIMITED and FULL. BT.601 primaries and the other SDR curves are not in the list, because the picture would not change with them.
- An override changes the picture at once, also on a stopped frame, and the playhead stays. The file value stays as it is, and AnyPlay never writes to the file. The LUT, the scopes, false color and peaking read the picture after the override and use the matrix in use; the scopes also use the range in use.
- An override lasts until the source closes. The next file starts at AUTO, a stream that connects again keeps it, and nothing saves it.
- What takes an override: a video file and a still take all four. An RGB picture (PNG, `gbrp`) has no matrix and no limited range, so only PRIMARIES and TRANSFER have a menu. A camera, an NDI source and a network stream take the same, from the next frame, and show no conflict because no header is read. A photo has no menus: its color comes from the develop, not from tags.
- The table shows the short name of a transfer (PQ, HLG) and the menu the full one.

**METADATA.** Everything that ffprobe reports, in sections: FORMAT, then each track, then the timecode tracks, then each chapter. A section name is a heading row, and a section has groups of rows: its plain fields (no heading), TAGS, and for a track also DISPOSITION (every flag, 1 or 0) and SIDE DATA (one row for each entry, named as ffprobe names it in snake case, for example `mastering_display_metadata` and `display_matrix`, with every field in the value). A long value wraps, and a press on a value copies it. A value of more than 16 384 characters shows cut there, with its full length on the next line ("8388608 CHARACTERS"); FIND searches the part that shows, and a press copies all of it. FIND is a fuzzy match on the key or the value: the typed letters must be in the text in order, with other letters between them (`mdsp` finds `mastering_display`), and case does not matter. A match ranks higher for letters that are next to each other and for letters at the start of a word. Rows go best first inside a group, groups best first inside a section, and sections best first. The matched letters show in the accent color. A group stays only with a matching row, and a section only with a matching group. COPY AS JSON puts the full ffprobe JSON on the clipboard. When FIND matches no row, the tab shows "NO TAG FOUND". The fixed summary of the file is the FILE, VIDEO and AUDIO tabs, so this tab does not repeat it. Vendor binary metadata (camera maker blobs) is out of scope.

**SCOPES.** The scopes of the displayed picture, with a row of four names that turn each one on or off (WAVEFORM, PARADE, VECTOR, HISTOGRAM), a COLOR / MONO segment and an OVERLAY button. At least one scope stays on. Section 7.16 gives the scopes.

### 7.9 Fact strip

A strip of eight cells, 48 px high, under the top bar. A cell has a caption over a value. A tag sits at the right end of the caption row. The strip shows what the header probe gives, so the facts that decide accept or reject need no press.

| Cell | Value | Tags | A press opens |
| --- | --- | --- | --- |
| CODEC | Short name from a fixed table in `anyplay-probe`, at most 20 characters ("ProRes 422 HQ"). A codec not in the table shows its ffprobe name in capitals | ALPHA when the track has alpha (grey). CC 3 with the count of caption tracks (grey, hidden at 0); a press on it opens the CAPTIONS tab | VIDEO |
| FRAME SIZE | "1920×1080" | The display aspect ("16:9", grey), or CONFLICT (amber) when the header's DAR and the frame size with the SAR disagree | VIDEO |
| FRAME RATE | "25 fps". While a file plays forward at up to 2x, the measured display rate follows ("25 fps · 25.0"), in grey. The measured rate is the nominal rate times the speed, less the frames dropped in about the last 1 s (mpv's output and decoder drop counters, without drops from a seek). mpv's `estimated-display-fps` is not used: it exists only in display-sync mode, and files play with `video-sync=audio`. It turns red, with the tag SLOW, when it stays more than 2% under the nominal rate times the speed for more than 1 s. Paused, stopped, shuttled and live: the nominal rate only | VFR LIKELY or VFR (amber), SLOW (red) | VIDEO |
| SCAN | PROGRESSIVE, or INTERLACED TFF or BFF | | VIDEO |
| COLOR | Primaries, range and SDR or HDR ("BT.709 LIMITED SDR") | One of OVERRIDE (with an X), CONFLICT, or ASSUMED when the player chose a value. Then HDR · TONE-MAPPED for PQ or HLG. All amber | COLOR |
| AUDIO | One track: channels, sample rate and bit depth ("2 CH 48 kHz 24 bit"). Two or more: the active track and its channels and rate ("T2 · 2 CH 48 kHz", "ALL · 16 CH 48 kHz", at most 18 characters), with the AUDIO TRACK list row of the active track as hover text. NO AUDIO without audio | "2 TRACKS" with two or more audio tracks (grey) | AUDIO |
| DURATION | Timecode from zero ("00:02:00:00"), or HH:MM:SS.t when the header gives no frame rate | | FILE |
| BIT RATE | "184 Mb/s" | | FILE |

- A value that the header does not give shows "--" in the caution color. In live mode and in the Empty state no header exists, and "--" is grey. In the Empty state the cells are disabled.
- After ANALYZE FILE a cell shows the analyzed value (the VFR tag from the packet scan, and the mean bit rate of all tracks together when the header gives none). ANALYZE RANGE does not change the strip, because the strip describes the file.
- Widths at 1280: FRAME SIZE 112, FRAME RATE 192, SCAN 144, COLOR 208, AUDIO 184, DURATION 120, BIT RATE 104, and CODEC the rest. At wider windows the spare width goes to CODEC. A cell never cuts its value.
- The COLOR cell shows the values that the picture has. With OVERRIDE an X shows at the right end of the caption row, and one press on it sets all four color tags to AUTO. The rest of the cell opens the COLOR tab.
- A vertical rule divides two tags in one cell, for example ALPHA and CC 2.
- A tag that does not fit beside its caption is left out, except a caution word or SLOW. A narrow cell (FRAME SIZE) lets the first tag use 11 px of the right padding, so the DAR does not meet the caption.
- The picture has no badges. The tags above are the only place that shows the color assumptions and the HDR state, besides the COLOR tab.

### 7.10 Drop overlay

While a file hovers over the window, an opaque overlay covers the window.

- If the window is Empty: one zone, "PLAY IN THIS WINDOW".
- If the window has a session: two equal zones. "PLAY IN THIS WINDOW" has the line "Closes the current file." and "OPEN NEW WINDOW" has the line "Keeps the current file open." The zone under the pointer has the selection style.

"OPEN NEW WINDOW" starts a second AnyPlay process with the path. The two windows share nothing (ADR 0007).

If the drop has more than one file, AnyPlay uses the first and the top bar shows the caution notice "ONE FILE ONLY" for 10 s. There is no playlist. AnyPlay is never the default app for a file type, and the Open With entries are in section 13.

### 7.11 CAMERA panel and live input bar

In live mode the timeline band holds the LIVE tag and three fields: DEVICE, MODE (size, frame rate and color in use) and AUDIO IN. A press on a field opens the CAMERA panel next to the band, on the side of the picture (7.2), with that row's list ready. OPEN CAMERA opens the same panel under the OPEN button. A long device name wraps to a second line and is not cut.

The panel is one form, a row for each choice:

| Row | Holds |
| --- | --- |
| DEVICE | The sources by name, grouped by kind: CAMERA, CARD, NDI. The kind is at the right of each row |
| SIZE | The frame sizes, the largest first, each with its shape (16:9, 4:3) |
| FRAME RATE | The rates of the chosen size, the highest first. 29.97 and 59.94 stay apart from 30 and 60 |
| COLOR | The pixel formats of the chosen size and rate, in plain words with the technical name, for example YUV 4:2:2 (UYVY) |
| AUDIO IN | The audio inputs and NO AUDIO |

A row with one value shows it as text and has no list. An NDI source sets its own size and rate, so SIZE and FRAME RATE say SET BY SOURCE, or show the value in use when it is known, and there is no COLOR row.

**Which values are offered.** The rows depend on each other from the top down. SIZE offers every size of the device. FRAME RATE offers only the rates of that size, and COLOR only the formats of that size and rate, so the panel cannot hold a mode that the device does not have. When a choice makes a lower value impossible, that row moves to the nearest one and says what it was, for example WAS 60 fps. Nearest means the same size if the device has it, else the nearest number of pixels; then the nearest rate, the higher of two; then the same color, else the best one.

**Default.** The mode that the operator used last on this device, or the nearest one if the device no longer has it. Else the best mode, in this order:

1. A video rate, 23.98 to 60, before a still-picture rate or a high-speed rate.
2. 16:9 at 720 lines or more, which is what the media that the operator checks looks like.
3. The most pixels.
4. The highest rate.
5. The color nearest to the signal: 4:2:2, then 4:2:0, then RGB. RGB is a conversion that the device made.

**Apply.** Nothing opens until the operator presses OPEN. On an open source the button is APPLY and is disabled until a value differs. A change does not apply by itself, because each one closes the device and opens it again: the picture goes black and the integrated loudness starts again, and three rows that depend on each other would cause that three times. After a failed open or a lost device the button is OPEN and takes the same choice.

**Keyboard.** The focus stays in the panel: Tab and Shift+Tab move through the rows and the button. Enter or Space opens the list of a row, the arrows, Home and End move in it, Enter takes a row, Esc closes the list and then the panel. A press outside closes the panel. The transport keys do nothing while it is open.

**The device lists** are read when the panel opens, then every 2 seconds while it is open, off the window thread, and again just before the open (section 5.1). The messages:

| State | Panel |
| --- | --- |
| No device | NO SOURCE FOUND |
| The list cannot be read | DEVICE LIST FAILED |
| The chosen device goes away | Its name stays, with DEVICE DISCONNECTED, and OPEN is disabled. It comes back by itself when the device does |
| Another app holds the device (macOS) | IN USE BY ANOTHER APP. OPEN stays enabled, because macOS can share a camera |
| Camera access denied | NO CAMERA PERMISSION, the line that says where the setting is, and OPEN disabled |
| Audio access denied and an audio input chosen | NO AUDIO INPUT PERMISSION and its line. NO AUDIO opens |

- The pickers hold only modes that open. A mode that only a compressed format offers is left out, because the raw capture of FFmpeg cannot open it. If no mode is known to open, all of them stay. A mode is a size, a frame rate and a pixel format. A rate range gives both its ends on Windows and only its top on macOS, because FFmpeg opens no other rate of the range there.
- A mode that fails to open shows "CANNOT OPEN" and the mode, for example "CANNOT OPEN 1920X1080 30 FPS", over the camera name. It never shows "CANNOT PLAY THIS FILE" or the player's own text.
- A video input that fails to open does not stop the audio input. The session opens the audio input alone, the meters and the loudness run, and the picture area shows the failure. If the audio input fails as well, the session is Failed. A camera that stops while it runs, and a denied permission, still end the whole session (section 5.4).
- Every time in live mode comes from one clock: the sidebar FROM and TO, the CLIP time, the TRUE PEAK time, the PLAYER DROPPED FRAMES and DECODE ERROR times and the loudness FROM. The clock is the time of day on this computer, as `HH:MM:SS`, or the timecode of the source when the source carries one. It starts at the first frame. The events of a stream that plays past midnight stay in the order in which they came. The readout at the left of the transport band still counts the time since open. The meters stamp frames with the stream time of the device, which is not the time since open, so every meter time goes through the clock before a panel shows it.
- The COLOR cell and the COLOR tab of a camera show the tags that the picture is read with. The camera's own value is NOT SET, and the value in use carries ASSUMED, because a camera rarely tags its frames. The value comes from mpv when it has decided one. Else the picture size decides it: BT.709 from 720 lines up, BT.601 below that, limited range. A frame in RGB (for example `bgr0`) has no matrix, so the MATRIX row shows RGB and the range is full. The channel order of an RGB frame is never changed. The tab also shows the pixel format. An override works as for a file (7.8), and a stream that lost its connection keeps it and its OVERRIDE tag.
- The meters of a live microphone read the level that arrives. A mono tone at -20 dBFS reads -20 dBFS peak, -20 dBTP true peak, and about -20 LUFS (the mono input plays on both outputs). The true peak is never more than 0.5 dB above the clip level.

### 7.12 Settings

One SETTINGS button in the top bar (section 7.3) opens one panel under it, 560 px wide and right-aligned to the button. The panel is the same at every window size. Esc, a press outside the panel, or a press on SETTINGS closes it. While it is open, the picture and the minimap take no press and no wheel, so a press on the picture only closes the panel. The A, G and Shift+0 keys wait, and the minimap still shows. There is no settings sheet. Cmd/Ctrl+, opens the panel.

**Windows and keys.** Cmd on macOS, Ctrl on Windows. Cmd+W closes this window, and the open file with it. Cmd+N starts a new, empty window as a separate process (ADR 0007). Cmd+, opens the settings panel. Cmd+/ shows the shortcuts panel: one row for each bound key, with what it does, built from the key table of the app, so the list cannot drift from the handlers. F1 opens HELP. In fullscreen, Cmd+, and Cmd+/ do nothing, and a settings or shortcuts panel that is open closes when fullscreen starts. Cmd+Q closes every AnyPlay window of this user: each window registers in a small local registry (a socket in a private per-user folder on macOS, a named pipe on Windows), and Cmd+Q sends QUIT to the others and then closes its own window. A window that gets QUIT closes the same way as with its close button, so the release steps of section 10.2 run.

**Escape.** One rule in the shell: each press of Esc closes the topmost open layer and no other. From top to bottom the layers are the timecode field of an IN or OUT cap, the menu of a color tag in the COLOR tab, the lists of the CAMERA panel, the CAMERA panel, the shortcuts panel, the ANALYZE menu, the OPEN menu, the caption list, the lists inside the settings panel (AUDIO OUTPUT, OUTPUT, LOUDNESS TARGET, LOAD, REPLACE, the factory LUTs), the settings panel, the OPEN STREAM panel and the AUDIO TRACK list.

The panel has one row for each setting, and each row is in a section under a heading in larger type with a strong line. The sections, in order: PLAYBACK (PLAY ON OPEN, SCRUB, HARDWARE DECODE), PICTURE (ALPHA BACKGROUND, LUT, LOG TO 709), AUDIO (AUDIO OUTPUT, BALLISTICS, LOUDNESS TARGET), CAPTIONS, WORKSPACE, APPLICATION (THEME, HELP), PLUGINS and PORTABLE. The rows of CAPTIONS are POSITION, SIZE, TEXT, BOX and OUTLINE. The panel scrolls inside the window when it is taller than the space under the top bar. The name is at the left and its state is at the right, so the operator sees both without a press. The last line of the panel is the build: "AnyPlay 0.1.0 · a1b2c3d · 2026-12-01", with "UNKNOWN BUILD" in place of the commit and date for a build with no git (a source zip).  The Empty state does not show the version.

| Setting | Control | Default | Effect |
| --- | --- | --- | --- |
| Play on open | OFF and ON, two joined segments | Off | A file starts to play when it opens |
| Scrub | SPEED and QUALITY, two joined segments | Speed | SPEED: keyframe seeks while the pointer drags, one exact seek on release. QUALITY: exact seeks all the way. Applies at once. SPEED also names the playback speed control; the operator chose the word |
| Hardware decode | OFF and ON | Off | Uses `hwdec=auto-copy`. Applies at the next open. The row says so |
| Alpha background | CHECKERBOARD, BLACK, WHITE and GRAY, four joined segments | Checkerboard | What shows behind transparent pixels. Applies to the picture at once |
| LUT | LOAD and CLEAR buttons, and LOG TO 709 with four slots as buttons, stacked at the full width of the control column: S-LOG3, LOGC3, V-LOG and C-LOG3 until the operator replaces them. REPLACE shows after CLEAR while a LUT is in use. A "..." button at the end of the row lists the factory LUTs | None | LOAD opens the system file dialog in the `LUTs` folder of section 13.1. When that folder has `.cube` files, LOAD shows them by name with OPEN FILE (the dialog) last. AnyPlay reads the folder when SETTINGS opens and parses a file only when the operator chooses it. A `.cube` file or a built-in log to Rec.709 curve changes the picture at once, as a `lut3d` filter in the video chain, or as a GPU shader where the filter cannot take the picture (ADR 0012). The row shows the name. Under the name, and on the LUT row of the COLOR tab, is what the picture does with it: APPLIED (grey), NOT AVAILABLE. NO PICTURE (caution) or FAULT with the reason (warning color; the picture is then plain). The line shows from the first picture, and comes from what mpv did, not from what was asked. A bad file keeps the old LUT and shows BAD LUT FILE with the reason. Only the picture changes: the meters, the scans and the facts do not. The LUT in use is not saved in the settings file. The COLOR tab shows the name, the state and a BAD LUT FILE line. The built-ins are curves only, with no gamut change. REPLACE lists the four slots by full name; a press puts the LUT in use, a file or a factory LUT, into that slot, latches it and saves the slots at once. "..." lists S-LOG3, LOGC3, V-LOG and C-LOG3, then RESET ALL. A press on a factory LUT puts it on the picture, whatever the slots hold, so REPLACE can put it in any slot. A slot shows the full file name, or the name cut in the middle when it is longer than the button, with the full name as its hover text. RESET ALL brings each slot back to its own factory LUT and leaves the picture as it is. It is off while each slot has its own. A press on a slot whose file is gone keeps the old LUT and shows BAD LUT FILE. An open window reads the slots of the other windows when SETTINGS opens |
| Audio output | A button with the device name and a caret | System device | Selects the output device |
| Ballistics | DIGITAL PEAK, VU, PPM I and PPM II, four joined segments | Digital peak | How the meter bars move (section 6.2). Applies at once |
| Loudness target | A button with the choice and a caret: NONE, EBU R128, ATSC A/85, STREAMING -14 LUFS, STREAMING -16 LUFS, CUSTOM | NONE | The target of section 6.2. CUSTOM adds three rows, INTEGRATED, TOLERANCE and TRUE PEAK LIMIT, each with - and + around its value. A press changes it by 0.5. INTEGRATED goes from -70 to 0 LUFS, TOLERANCE from 0 to 10 LU, TRUE PEAK LIMIT from -20 to 0 dBTP |
| Position | FILE, BOTTOM and TOP | File | FILE keeps the positions that the file gives, 608/708 included. BOTTOM and TOP put every text caption there, inside title safe (`sub-margin-x` and `sub-margin-y` of 5% of the picture). Applies at once |
| Size | S, M, L and XL, four joined segments | M | mpv `sub-scale` 0.75, 1, 1.5 and 2. Applies at once |
| Text, Box, Outline | TEXT: WHITE, YELLOW and HEX, then a field for the hex color (`#RRGGBB`) and a swatch button. BOX: OFF and ON, then a slider for its opacity, 0 to 100% in steps of 5. OUTLINE: OFF and ON | White, box on at 75%, outline on | The look of a plain text caption. The box keeps 8 px of a 720 px high picture clear around the text. A color typed in the field applies when it has six digits, and selects HEX. Text that is not a color goes back to the saved one. A press on the swatch opens the color picker of the operating system at the saved color. A color picked there applies and selects HEX. On macOS the color follows the picker while it moves; on Windows it applies at OK. The picker closes with the app. Linux has no picker, and the swatch takes no press. The settings file keeps the hex color, also while WHITE or YELLOW is in use. ASS keeps its own styles, and a bitmap track (DVD, PGS, DVB) is an image, so these rows and SIZE do not change it. Applies at once |
| Workspace | One row for each unit that may leave the window (METERS, LOUDNESS and the seven tabs), with DOCK, FLOAT and HIDE, three joined segments. A scope that is out of the SCOPES tab has a row under SCOPES with DOCK and FLOAT, and DOCK puts it back in the tab. Then ALL with RESTORE DEFAULTS | Dock | DOCK puts the unit back where it was. FLOAT gives it its own window. HIDE takes it off the screen (7.2). RESTORE DEFAULTS brings back the default layout, column width and meter height. It is off while nothing is changed. Applies and saves at once |
| Theme | SYSTEM, DARK and LIGHT, three joined segments | System | SYSTEM follows the OS and changes with it, with no restart. The picture surround and the alpha backgrounds stay dark in LIGHT. Applies at once |
| Help | OPEN HELP | | Opens the documentation in the browser, from the copy in the package (section 13), with no network. F1 does the same from anywhere, except while a text field has the keyboard. The browser is the operator's own program, so it stays open when the window closes |
| Install DeckLink plugin | OFF and ON, with the state at the right | Off | ON downloads the DeckLink helper and installs it. OFF removes it. See section 5.5 |
| Output | A button with the output and mode, and a caret | NO OUTPUT | Sends playback to a DeckLink card. Shows only while the plugin is installed |
| Portable settings | MAKE PORTABLE and ? | Off | The only row of PORTABLE, the last section. MAKE PORTABLE makes the folder of section 13.1, copies the settings and the LUT files into it, and uses it at once. The row then shows ON and the path. ? opens and closes a help text under the row, with the path that the button uses. A failure shows its reason in the caution color and changes nothing |

**Scrub and backward play.** The seeks of a drag and of a backward play go out one at a time: the newest target waits until mpv shows the picture of the seek in flight, and older targets are dropped. A seek in flight is never cancelled by a later drag step, because a seek of a long GOP at 4K takes longer than a step and would never show a picture. The release (and a click) does replace a drag step still in flight. Budgets are in section 11. Backward play starts as a chain of exact seeks (the seek chain), and `play-direction=backward` of mpv does not replace it: that does not play a long GOP (no picture in 2 s on a 250-frame GOP, 600 MB of RSS). To keep the chain fast: the demuxer back cache grows to two GOPs of packets during a backward play (from the video bitrate, never above 256 MB) and goes back to 16 MB when it ends; when the operator has run ANALYZE FILE, its packet scan gives the GOP length, and a chase target more than one GOP from the seek in flight replaces that seek (the seek that replaced it then runs until its picture shows, so slow seeks cannot replace each other without end); and above 2x, once three exact chase seeks of the file in a row take over 100 ms each, the chase seeks to keyframes and shows what lands, as a shuttle does, until the file is opened again, and a stop then seeks once to the exact frame of the playhead. One slow seek is a hiccup: keyframes 1.2 s apart give 3 pictures a second at 4x. mpv's reverse play stays in the code for measurement only, used when one decoded GOP fits 1 GB. The GOP length is the maximum keyframe interval of the scan in seconds, because the longest interval bounds what an exact seek decodes. An all-intra file gives one frame. It is not known before the scan, after a scan of a range only, and for a file with fewer than two keyframes; the back cache then allows for 10 s and no backward seek replaces another. Each new file starts with it not known, and AnyPlay never starts a scan to get it.

**Backward play from kept pictures.** An exact seek into a long GOP decodes from the keyframe for each picture that it shows. The picture ring decodes a run of frames once, keeps their pictures as textures and shows them in reverse, while the next run below is decoded. One mpv core does both, so the LUT, the captions and the color are the same in the two. The ring is on only where it keeps up, and measured times of this file on this machine decide that, never the name of a CPU, a GPU or a platform:

| Step | Rule | Reason |
| --- | --- | --- |
| Start | J always starts the seek chain at once | There is no wait and no black picture |
| Try | Three seeks of the chain in a row take longer than 1.75 frames of the file each, and the slowest of the last three seeks alone fits the limit of the next row but one | A chain that shows each frame, or most of them, needs no help, so a file with a short GOP plays as before. Under this limit a trial could cost more than the ring wins. One slow seek is a hiccup. If the seeks alone are too slow, no run can fit |
| Check | With the last picture of the chain still on screen, mpv decodes the next three frames above it. They must take no longer than three times what the take-over limit leaves for one picture | mpv already stands there, so this needs no seek. It refuses most slow machines in 0.1 s at most |
| Trial | The ring decodes a run of 5 pictures, still with that picture on screen. It ends early when it can no longer pass, or when it is 0.06 s behind its share of the limit | The decoder can have the first frames ready, so three frames are not enough proof. The core that decodes the trial cannot make pictures for the chain at that time, so the trial must be short |
| Take over | The slowest of the last three seeks, plus N times the mean time of a picture, is at most 80% of the time that N pictures are on screen. N is the length of a full run | A run must be ready before the one on screen ends. The other 20% is for a run that is slower than the one before |
| Go back | After the take-over, the ring is more than 0.5 s late in total. Each second of play forgives 0.1 s | Single late pictures do not end the ring. A ring that is slow all the time does |
| No change back and forth | After a check or a trial that fails, or a ring that goes back, the seek chain makes the rest of that backward play. After two of them in one file, all of its backward plays until it is opened again | Each change can cost a short stop of the picture |

The ring goes on from the frame below the one on screen, and the chain goes on from the last picture of the ring, so neither change moves the playhead forward or skips. After a check or a trial that fails, the chain goes on where its playhead is by then, as after any slow seek, so the play loses no time. The last picture stays on screen until the first seek after a ring has made its own. A failure costs the operator one longer stop of the picture: the three frames and the next seek of the chain, and at most one seek and six frames more when only the trial finds it.

The ring works up to 2x. Above that the seek chain makes the pictures. A change of the speed applies the take-over rule again with the times of the last run. The ring also ends, with no failure counted, when the kept pictures no longer match: a change of the LUT, a color override (7.8), the captions, the zoom or the size of the picture, and a hidden window. The chain goes on, and can try again.

The kept pictures and the one that mpv draws into take at most 384 MiB of video memory, at 4 bytes for each pixel of the picture in the window, with or without alpha. That is 47 pictures at 1920 x 1080 and 11 at 3840 x 2160. A picture that leaves room for fewer than 8, as in a window with 5K or 8K pixels, has no ring. The frame size of the file does not count here, only its decode time. The textures are free at the next paint after the backward play ends for any reason: PAUSE, a play forward, a frame step, a seek, another file, close, or a hidden window (which then gets one paint for it). Frame number, timecode and captions are those of the picture on screen, the scopes, FALSE COLOR and PEAKING read that picture, and the meters show no level, as in each backward play.

- The chosen segment is latched (neutral fill, never the accent). A press on the other segment changes the setting and saves it at once. A press on the chosen segment does nothing. No setting waits for a device.
- A press on the AUDIO OUTPUT button reads the devices again and shows them in a list under the button. SYSTEM DEVICE is always the first row, so the list never opens empty. A long device name wraps to a second line, on the button and in the list, and the row grows. The name is not cut. A press on a row selects it and closes the list. Esc closes the list first, then the panel.

Settings live in one small file (section 13.1). A change saves at once. A missing or damaged file gives the defaults.

### 7.13 Label vocabulary

Every label comes from this table, from the field names in section 7.8, from the scope names in section 7.16, or from section 9. One word has one meaning. UI text uses American spelling ("COLOR"), as ASD-STE100 does.

| Word | Meaning in AnyPlay | Not used for this |
| --- | --- | --- |
| OPEN | Start a session from a source | Load, import |
| CLOSE | End the session | Eject, unload |
| DEVICE | The source that live mode opens | Input, camera (as the picker's name) |
| APPLY | Open the source in use again with the new choices | Save, update |
| EXIT | Close the window, when no session is open | Quit, leave |
| PLAY | Move forward in time at a speed | Run, start |
| PAUSE | Hold on the current frame | Stop, halt |
| GO TO | Move the playhead to a named place. On a transport button the caption is the short form: START, END | Jump, skip, seek |
| ANALYZE | Start the jobs. ANALYZE FILE reads the whole file | Scan, measure, calculate |
| CANCEL | End the jobs or a sheet with no result | Stop, abort |
| RESET | Clear held values, send a range point back to its end, or bring the built-in LUTs back | Clear, zero |
| IN, OUT | The start and the end of the range | Start, end, A, B |
| LOOP | Play the range again and again | Repeat, cycle |
| FIND | Show the rows that match the typed letters | Search, filter |
| SETTINGS | The panel that holds the settings | Options, preferences |
| HELP | The documentation that ships with the app | Manual, guide |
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
| VALUE IN USE | The value that the picture has now | Player value, effective |
| AUTO | The tag of the file, or the value that the player assumes | Default, off, none |
| OVERRIDE | A value that the operator put over a color tag | Force, manual, custom |
| CONTAINER, BITSTREAM | The two places of a color tag in a file | Wrapper, stream |
| NOT IN HEADER | The header probe cannot give the value | N/A, unknown |
| ASSUMED | The player selected the value | Guessed, default |
| ANALYZED | The value comes from ANALYZE FILE | Exact, scanned, measured |
| ALPHA | The channel that gives the opacity of each pixel | Matte, transparency |
| FILL | The picture of a track with alpha, over the alpha background | Color, foreground |
| KEY | The alpha shown as grey: white is opaque, black is transparent | Matte, mask |
| PORTABLE | The settings are in a folder beside the app | Export, sync |
| LUT, LOAD, CLEAR | LOAD reads a .cube file as the LUT. CLEAR takes the LUT off | Import, reset |
| REPLACE | Put the LUT in use into a slot of LOG TO 709, in place of what it holds | Save, overwrite, swap |
| CAPTIONS | The caption tracks of a file, and the setting that shows them | Subtitles, CC (alone) |
| CUE | One timed caption | Subtitle, event, line |
| SHOW | Make visible on the picture | Display, enable |
| SOURCE | The file a sidecar caption track comes from | Origin, path |
| CHANNEL, SERVICE | The 608 caption channel (CC1 to CC4), and the 708 caption service (SERVICE 1 to 6). CHANNEL is a caption channel only in the CAPTIONS section | Field, stream |
| DEFAULT, FORCED | The disposition flags of a track: the file asks to show it first, or to show it always | Preferred, burned |
| UNDEFINED | The file gives no language for the track (`und`, empty or missing) | Unknown, none |
| UNKNOWN CODE | The language code is not in the ISO 639 table | Invalid, bad |
| WORKSPACE | Where the units of the window are | Layout (the channels of a track) |
| DOCK, FLOAT, HIDE | Put a unit in the main window, in its own window, or off the screen | Attach, pop out, close |
| MOVE | Drag a unit to another place | Undock |
| RESTORE DEFAULTS | Bring back the first layout | Reset |
| NOT SUPPORTED | The player cannot decode this track | Unknown, failed |

The word list in `crates/ui/approved_words.txt` starts from this table. A person with the ASD-STE100 dictionary reviews it once before release (Open question 8).

### 7.14 Gaps between this spec and the design

The design owner must settle these. Until then the build follows the "build as" column.

| Item | Gap | Build as |
| --- | --- | --- |
| OPEN with a session open | The mock shows one OPEN button | A two-choice menu, OPEN FILE and OPEN CAMERA |
| Live input bar | The mock shows VIDEO IN and AUDIO IN selectors | DEVICE, MODE and AUDIO IN fields that open the CAMERA panel |
| ANALYZE FILE in progress | No progress, CANCEL or result layout | Progress and CANCEL replace the ANALYZE button in the FILE tab. Results are readout rows and one graph in the FILE tab |
| Error text in the picture area | Not in the mock | Label style, centered, with the warning color and one line of reason |

### 7.15 Alpha view

A video track has alpha when the header probe gives a pixel format with an alpha plane (for example `yuva444p12le` from ProRes 4444). Then:

- The CODEC cell of the fact strip shows the tag "ALPHA" (7.9).
- The picture has no badge: the tag in the fact strip is the only sign of alpha, so nothing on the picture looks like a button.
- The ALPHA VIEW switch shows in the top bar, at the right, before SETTINGS and FULLSCREEN. The name and the summary give up the width that it takes. It has three positions, FILL, KEY and SPLIT, and the chosen one is latched. A press on a position goes there. It is hidden for a track without alpha and for a picture with error text.
- The A key goes to the next position from anywhere. It waits while the settings panel or the drop overlay is open. Fullscreen hides the top bar, so there the A key shows a short notice that names the new view (`ALPHA VIEW: KEY`) for 2 s, centered just above the transport band.

| View | Picture |
| --- | --- |
| FILL | The picture over the alpha background (7.12). The default |
| KEY | The alpha as grey: white where the pixel is opaque, black where it is transparent |
| SPLIT | The picture area splits into two equal halves. Fill on the left, key on the right, each letterboxed in its half |

The view is saved. A settings file from before has `fill`, `key` or `fill_key`: they load as FILL, KEY and SPLIT.

mpv draws a track with alpha with the alpha kept (`background=none`, premultiplied). The app's own GL pass draws the backdrop or the key, so a change of view or background needs no new open and no FFmpeg filter. Hardware decode can drop the alpha plane (VideoToolbox with ProRes 4444), so a track with alpha always decodes in software, whatever the hardware decode setting is.

### 7.16 Scopes

The SCOPES tab (7.8) shows the scopes of the picture that the operator sees. The GUI is full, so scopes have no panel of their own. They are a drawer tab, and the same scopes can also show small over the picture (OVERLAY). The windowed overlay starts at the bottom left of the picture and floats in the same frame as the fullscreen one (section 6): the strip with grip dots, the drag, the corner snap with the glide, the resize grip, and HIDE. It stays inside the picture area: when the window or the drawer resizes, it keeps its corner and its size clamps. The windowed and the fullscreen overlay keep separate places and sizes, and neither is saved. The four names are toggles: any set can be on, and the last one on cannot be turned off. The tab splits its area among the scopes that are on: one fills it, two stack, three or four make a 2 x 2 grid in the order of the names (three leave the last cell empty). VECTOR keeps its square plot, centered in its cell. The overlay shows the same set side by side in one strip, also a scope that left the tab; its default width grows with the count. OVERLAY, or the S key with no other modifier and no text field in use, turns the overlay on and off. The overlay is hidden in the Empty state, over an error in the picture area, and while the drop overlay or the settings panel is open. The choice of scopes and the overlay are not saved.

| Scope | What it shows |
| --- | --- |
| WAVEFORM | Luma of each picture column. The IRE scale (0 to 100) is on the left and the 8-bit code values are on the right |
| PARADE | Red, green and blue as three waveforms side by side, on the same scales |
| VECTOR | Cb against Cr. Boxes mark the six color targets (R, YL, G, CY, B, MG) at 75% and 100%. A line marks the skin tone line at 123 degrees from +Cb |
| HISTOGRAM | Four strips: LUMA, R, G and B, with a code value axis under them |

- The scopes read the frame as displayed, so the color transform of ticket 104 (a LUT) is in the data. Luma and Cb, Cr use the matrix in use (7.8): an override, else the value that the player reads the picture with, else the tag. They know BT.601, BT.709 and BT.2020, and any other matrix counts as BT.709. The code value scale uses the range in use: for limited range, 0 IRE is code 16 and 100 IRE is code 235; for full range, 0 and 255.
- The player gives a frame that is reduced to at most 480 x 270 before it is binned, so the cost is the same at HD and at 4K. Every scope that is on bins that one reduced frame.
- A scope can leave the tab (7.2). In its own place it shows whether its name is on or off, with the COLOR / MONO mode of the tab. The tab then lays out the scopes that stayed.
- Only the scopes on screen are binned, each once, from one read of the frame: those of the tab while it shows, those in places of their own, and those of the overlay. With none, no frame is read. `Output::scope_kinds` tells `app` which.
- The plot area of every scope is a dark well in both themes, as on a hardware scope. The frame around it follows the theme.
- A COLOR / MONO segment in the SCOPES tab picks the trace of every scope. MONO is grey. COLOR: a WAVEFORM point takes the mean color of the picture pixels in its bin, at the bin's brightness; PARADE traces R, G and B in red, green and blue; a VECTOR point takes the hue of its Cb, Cr angle; HISTOGRAM fills R, G and B in their color and LUMA in grey. The trace colors are picture colors, not the status colors, so a red or yellow trace is not a warning. The mode starts at MONO and is not saved.

### 7.17 Picture geometry

- The picture shows with the display aspect that mpv reports, so an anamorphic file (1440×1080 with a 4:3 pixel) fills a 16:9 frame and a square-pixel file shows unchanged. The VIDEO tab shows the SAR and the DAR as the header gives them. A header with no SAR means square pixels.
- Field order shows in the SCAN row: PROGRESSIVE, or INTERLACED TFF or BFF. A header with two field orders that disagree is a caution (FIELD ORDER CONFLICT in the CHECK row). The probe gives the test (`field_order_conflict`). The header probe alone gives one value, so the row shows only when a second source supplies the other value.
- ANALYZE runs the `bbox` filter (cropdetect is GPL-only in FFmpeg) over 30 frames from the middle of the file, after the packet scan and in the same job thread, so the job count does not change. It gives the active picture (width × height) and the bars (TOP, BOTTOM, LEFT, RIGHT in frame pixels, or NONE) in the VIDEO tab. A failed step leaves the rows out. It does not fail the analysis. The step ends at once on CANCEL and on close.
- The safe-area guides are two frames drawn over the video: ACTION SAFE at 90% and TITLE SAFE at 80% of its width and height. The G key toggles them. They are off at start, are not saved, and are hidden for a picture with error text and while the drop overlay or the sheet is open. They need no bar, row or control. The menus and panels go over them.

### 7.18 Captions

AnyPlay shows the captions of a file on the picture. The captions are the picture's own content, so they are not an overlay.

| Kind | Source |
| --- | --- |
| Embedded CEA-608/708 | A/53 data in H.264, HEVC and MPEG-2 video. mpv makes a track of it when the decoder finds the data in a frame, so only a stream that carries it gets one. It appears after the first frames, not at open, because the header probe cannot see it. `sub-create-cc-track` stays off: it would add an empty track to every video stream at open |
| Container text | mov_text (MP4, MOV), SRT (Matroska), ASS and SSA, WebVTT. libass draws it with the bundled Unifont, the face of the cue list (`sub-fonts-dir`, `sub-font`); ASS keeps the fonts it names, unless POSITION TOP or BOTTOM forces the caption style |
| Container bitmap | DVD, PGS and DVB, drawn as images |
| Sidecar | A `.srt`, `.vtt`, `.ass` or `.scc` file with the same base name in the same folder, in that order. It loads at open. mpv's own search (`sub-auto`) stays off, so the rule is in one tested place in `app` |
| OPEN CAPTION FILE | A caption file that the operator picks. It becomes a track named by its file, and it shows |

- A file with captions opens with them on. The C key shows or hides the captions, until the next open. Shift+C picks the next track, and after the last track it goes to OFF. Both work in file mode only. In live mode there are no caption tracks: the keys do nothing, the caption selector, the CAPTIONS section of the VIDEO tab and the CC tag are hidden, and the CAPTIONS tab says NO CAPTIONS IN LIVE MODE.
- A change shows on the picture at once, also when paused. Selecting a track while the captions are off turns them on.
- The caption selector is in the top bar, left of ALPHA VIEW. It shows only for a file with caption tracks, and not with error text. Its button reads CAPTIONS OFF, or CAPTIONS and the number of the track that shows, and keeps one width. It is latched while captions show, because they change the picture that the operator checks; it has no caution color, because that is a choice and not a fault. It opens a menu: OFF, one row for each track with its number, short name and language (when the file gives one), and OPEN CAPTION FILE. The choice that applies is latched.
- The CAPTIONS section of the VIDEO tab has the facts of each track and no selector. Each track has a heading with its number and short name ("CAPTIONS 1  CC1", "CAPTIONS 2  SRT"), then the rows FORMAT, LANGUAGE, CHANNEL (CC1 to CC4) or SERVICE (708), DEFAULT, FORCED, SOURCE (a sidecar's file name), CUES, FIRST CUE and LAST CUE. The section shows only for a file with caption tracks. A file with none gets one from OPEN CAPTION FILE on the CAPTIONS tab (7.19).
- FORMAT is one of CEA-608, CEA-708, SRT, MOV TEXT, ASS, WEBVTT, SCC, DVD BITMAP, PGS BITMAP and DVB BITMAP. A track the player cannot decode shows its codec with NOT SUPPORTED.
- LANGUAGE is the ISO 639 code and its English name ("eng" and "English"). A missing tag, `und` or an empty value shows UNDEFINED. A code that is not in the table shows the code with UNKNOWN CODE. `zxx` is a value (No linguistic content), not a caution.
- CUES, FIRST CUE and LAST CUE are NOT IN HEADER until ANALYZE FILE. Then the packet scan counts the subtitle packets that carry text (an empty mov_text sample is not a cue, and a bitmap packet is a cue), and the first and last cue are file timecode, under the caption ANALYZED. A track with no cues shows 0 with NO CUES. A 608/708 track or a sidecar is not in the packet scan, so its cue rows stay NOT IN HEADER.
- Close frees the sidecar tracks and the 608 track with the core.

### 7.19 CAPTIONS tab

A list of the cues of the selected caption track, in time order, with a vertical timeline at its left. Each row is the cue text, wrapped, with its line breaks. Hover over a row gives FROM and TO: the file timecode of the first and the last frame that show the cue. Markup and positions are left out. The list is in the bundled Unifont, so that every script looks the same; it covers the basic plane, so no emoji. It does not join Arabic letters or order right-to-left text; the picture does. Elsewhere in the app, Unifont gives the characters that the Atkinson files lack. The tab follows the selected track (the top bar selector, Shift+C, OPEN CAPTION FILE), and it lists the track also while captions are off.

- **Timeline.** A row covers the time from its cue to the next one. The track has a tick for each cue with the seconds and frames of its first frame, a line across the list with the full timecode above the first cue of each minute, each mark scrolling up to park at the top of the list, where the next one pushes it out. A row's seconds and frames sit under the same digits of the mark. Under a scrub on the timeline the list slides with the time, and a bar for as long as the cue is on screen. A playhead line moves down it. A press on the track seeks there, and a drag scrubs, as on the timeline; the list holds still during the press.
- **Press.** A press on a row, or Enter on it, seeks exact to the first frame that shows the cue, playing or paused.
- **Mark.** The cue on screen at the playhead is latched. Overlapping cues are all latched. Between cues nothing is latched. The mark fades from cue to cue.
- **Follow.** The list keeps the last cue that started one third of the way down, and glides there. A move longer than the list is high jumps. A paused, settled list asks for no repaint.
- **Hand scroll.** A turn of the wheel or trackpad over the list, or a press on its scroll bar, stops the follow. It starts again with a press on a cue, when play starts, with a new track, and when the tab opens again.
- **Reading.** A sidecar is a small text file and is read when the tab shows. A track inside the file needs a read of the whole file, so it is a job (section 8) that starts only on an operator action: a press on the CAPTIONS tab or the CC tag, or a track pick while the tab shows. A file that opens while the tab already shows gets the button READ CAPTIONS, because open runs the header probe only. The job shows READING CAPTIONS with CANCEL, which goes back to READ CAPTIONS. A pick of another track cancels it too, and it dies with close. Its result is kept until close. A failed read shows CANNOT READ CAPTIONS with the tool's last error line, and a new press on the tab reads again.
- **States with no list.** NO CAPTIONS, with OPEN CAPTION FILE; BITMAP CAPTIONS HAVE NO TEXT (DVD, PGS, DVB); NO LIST FOR EMBEDDED CAPTIONS (608 and 708 in the video frames are known only as they play); NOT SUPPORTED; NO CUES; NO CAPTIONS IN LIVE MODE.

### 7.20 View aids

FALSE COLOR and PEAKING change only the picture that the window shows. The meters, the scopes, the facts and the file do not change. Both are off at each start and are not saved. Their buttons are in the SCOPES tab, and E and P work in the window and in fullscreen.

Both read the picture as displayed, with its LUT and after tone mapping, as the scopes do (7.16). So a level on the picture is the level on the waveform, and the bands judge the picture that the operator sees. With a log picture, load its LUT first: without it the levels are those of the log signal. IRE is the luma of the displayed full-range RGB, with the matrix in use, as in the scopes. The range in use is already applied: 0 IRE is black for limited and full range.

FALSE COLOR shows the picture in grey and paints these bands. A legend at the top of the video names them.

| Band | IRE |
| --- | --- |
| CRUSHED | 0 to 2.5 |
| NEAR BLACK | 2.5 to 10 |
| MID GRAY | 38 to 44 |
| SKIN | 52 to 60 |
| NEAR CLIPPED | 90 to 99 |
| CLIPPED | 99 and more |

PEAKING marks a pixel whose luma differs from a neighbor by more than the limit of the sensitivity: LOW 20%, MID 12%, HIGH 6% of full range. When the picture shows larger than its own size, the neighbor is one source pixel away, so zoom does not remove the marks. When it shows smaller, the neighbor is the next screen pixel, so zoom in to judge fine focus. Its color is RED, GREEN, BLUE or YELLOW. MID and RED are the start values.

## 8. Jobs

A job reads the whole file, or with ANALYZE RANGE only IN to OUT. ANALYZE FILE or ANALYZE RANGE in the FILE tab starts both jobs. They show one progress value as a percentage of file duration, CANCEL ends both, and close kills both. A job runs as a child process at low priority. Its results stay until close.

| Job | Tool | Gives |
| --- | --- | --- |
| Packet scan | ffprobe packet list, no decode | Bitrate graph (one value for each second, for each track), minimum, mean and maximum bitrate, keyframe interval (minimum, usual, maximum), exact frame count, exact frame numbers, CONSTANT or VARIABLE frame rate as a fact |
| Cue read (CAPTIONS tab, 7.19) | ffprobe packet dump of one subtitle track | Start, end and text of each cue. It starts from the CAPTIONS tab, not from ANALYZE, and has no percentage |
| Loudness scan | ffmpeg audio decode with the same measuring filters as the tap | For each channel: sample peak and whether it is silent for the whole file. For each qualifying track and for the monitor pair: integrated loudness, loudness range, true peak. Also two time series: the sample peak of each channel and the momentary loudness of each source, at one value for each 100 ms and at most 4000 points (a longer series keeps the highest value of each group) |

Rules:

- The two jobs run at the same time as two child processes. If one fails, the other continues.
- The loudness scan does not start if the file has no audio.
- The analyze graphs (bit rate, sample peak, momentary loudness) are 220 px high and have labeled axes: the value axis has gridlines with numbers and the unit at the top (Mb/s, dBFS, LUFS); the time axis has up to five labels. The time axis counts frames for a file with a frame rate: each label sits on a frame start and shows the timecode of that frame (`HH:MM:SS:FF`), and the time in the stats box is the timecode of the frame under the pointer. A file with no frame rate or timecode shows whole seconds (`HH:MM:SS`), and a label that would repeat another is left out. No label shows decimals of a second. The level graphs run from -60 to 0.
- A graph has two crosshairs. A thin muted line marks the play position. A white line pair follows the pointer and a box shows the time, the line (TRACK n, CH n or the loudness source), the value and the unit at that point. The pointer crosshair draws over the play-position line.
- While the file plays, the time axis shows a 60 s window that follows the play position (the whole file if it is shorter). It shows the whole file when stopped.
- The operator can zoom the time axis. The value axis keeps its scale. The wheel and a trackpad pinch over the plot zoom around the pointer, from the whole file down to 2 s or 20 values across, the wider one. For a file with a frame rate both ends of the window snap to frame starts. A thinned series stops where one value is 4 px wide. While zoomed, a drag pans and stops at the ends of the file, and a double click shows the whole file again. A zoom fixes the window, also while the file plays. The graphs of one tab share one window. A zoomed graph shows its time range in the top right corner, for example `00:01:10:00 – 00:01:40:00` (`00:01:10 – 00:01:40` with no frame rate). The zoom is not saved: it resets when a file opens or closes and when a new scan replaces the results. At the whole file, a wheel turn that zooms out scrolls the tab, and a tab scroll that carries a graph under the pointer goes on scrolling instead of zooming it.
- SMOOTH above the graphs of a tab sets the smoothing of all graphs: OFF, LOW (the default, 1 s) or HIGH (5 s). It is a centered moving average over that time. It stays inside each run of values and never fills a gap. It changes only the drawn line. The stats under the pointer, the minimum, mean and maximum rows, the peaks and the faults use the raw values. Under a smoothed line, a faint line shows the highest raw value in each pixel column, so no peak is hidden. The setting is saved.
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
| CH n NO SIGNAL | Caution | No | On the meter of the channel and in the AUDIO tab only: no event, no timeline mark and no sidebar entry, because silence is normal in many files | Sample peak below -90 dBFS for 2 s of playback | The level comes back, or RESET |
| CH n CLIP | Warning | Yes | Clip light, fault mark | Sample peak at or above -0.1 dBFS | RESET, or a press on its channel (7.5) |
| Level above true-peak limit | Caution | No | Amber bar segment, true peak cell | True peak above -1 dBTP (setting) | When level falls |
| TRUE PEAK | Warning | Yes | True peak cell | True peak above 0.0 dBTP | RESET |
| COLOR ASSUMED | Caution | Yes | NOT SET and ASSUMED in the COLOR tab, ASSUMED tag in the fact strip | A color tag is absent or "unspecified" | Never |
| COLOR TAG CONFLICT | Caution | Yes | CONFLICT with both values in the COLOR tab, CONFLICT tag in the fact strip | The container and the bitstream state different primaries, transfer, matrix or range (4.1) | Next open |
| COLOR OVERRIDE | Caution | Yes | OVERRIDE in the COLOR tab, OVERRIDE tag with an X in the fact strip | The operator put a value over a color tag | AUTO, the X, or next open |
| HDR · TONE-MAPPED | Caution | No | Fact strip tag, COLOR tab | PQ or HLG transfer in use | Never |
| FRAMES MISSING IN FILE | Caution | Yes | VIDEO tab count, fault marks, sidebar entry with the count of frames | The packet scan of ANALYZE finds a gap in the video times of a CFR track above 1.5 times the usual frame interval, whole frames long. Each gap is an event at the time of its first missing frame. The end of the media is a gap too when the header has a frame count for the video track (MP4, MOV and AVI; not Matroska or MXF), and both this count and the duration of the track say that frames must follow, as in a file that was cut in a copy. ANALYZE of a range does not check the end | Next open. RESET keeps it, because it is a fact of the file |
| PLAYER DROPPED FRAMES | Info (grey) | Yes | VIDEO tab count, sidebar entry with a caution line in `status-warn`. When plain play at 1x stayed more than 2 % below the file's frame rate for 1 s, the line is DECODE IS SLOW with the lowest measured rate and the file's rate (for example DECODE IS SLOW: 46.0 OF 59.94 fps), kept until the next file. Otherwise the line is TURN ON HARDWARE DECODE, only while the HARDWARE DECODE setting is off (a codec with no hardware decoder or a track with alpha decodes in software with the setting on, and then there is no hint). The rate is mpv's estimated display rate | mpv drops frames or the decoder drops them while the file plays, or an NDI picture does not reach mpv (5.7) | RESET |
| VFR LIKELY, VFR | Caution | No | VIDEO tab, tag in the fact strip | Header rates differ, or packet scan result | Never |
| DECODE ERROR | Warning | Yes | Fault marks | A decoder reports a damaged picture or damaged sound. Pictures that cannot be decoded because the play or a seek starts between keyframes do not count, and hardware decode that does not start does not count. The time is the playhead. An error during a seek that ends before its target, as past the end of a cut file, has the time of the frame that shows | Next open |
| ALPHA NOT DECODED | Caution | Yes | Sidebar entry; the picture shows opaque, with no ALPHA VIEW switch | The header probe finds an alpha plane, and the decoder gives a picture format with none | Next open |
| CANNOT PLAY THIS FILE | Warning | Yes | Picture area, with the reason and, for a reason that AnyPlay knows, a help line that says what to do. The tabs and the fact strip keep the header probe | mpv cannot load the file; mpv cannot start a decoder for a track; the video decoder fails on 12 frames before the first picture; or no picture comes 20 s after the open (photos excepted). The reasons with a help line: no decoder, decoder failed, no picture, no audio or video played, unknown file format | Next open or close |
| FILE NOT FOUND, CANNOT READ FILE | Warning | Yes | Picture area | Open fails, or a read fails during playback (the share went away) | Next open or close |
| STATS NOT AVAILABLE | Caution | Yes | Tabs | Header probe failed or timed out | Next open |
| ANALYSIS FAILED | Warning | Yes | FILE tab, with the tool's last error line | A job exited with an error | Next ANALYZE FILE |
| CANNOT OPEN (mode) | Warning | Yes | Picture area, with the camera name | The camera mode does not open. The audio input keeps running | Next open |
| CAMERA DISCONNECTED | Warning | Yes | Picture area | Device stops | Next open |
| NO CAMERA PERMISSION, NO AUDIO INPUT PERMISSION | Warning | Yes | Picture area | System denied access | Next open |
| NO AUDIO OUTPUT | Caution | Yes | | No output device | Device returns |
| MORE THAN 32 CHANNELS | Caution | Yes | Meters | Channel count above 32 | Never |
| SETTINGS NOT SAVED | Caution | No | Top bar notice after the summary | The settings file could not be written, for example on a read-only or full drive. The change stays in this window only | Next open or 10 s |
| ONE FILE ONLY | Caution | No | Top bar notice after the summary | A drop had more than one file | Next open or 10 s |

The "~" mark on an approximate frame number is grey. It is not a fault.

### Caution values

A word that stands in place of a value, or that says the player supplied or doubts the value, shows in the caution color (`status-warn`) in the fact strip, the tabs and the readout caption. The words are NOT SET, NOT IN HEADER, STATS NOT AVAILABLE, TIMECODE NOT SET, ASSUMED, CONFLICT, OVERRIDE, VFR LIKELY, VFR, TONE-MAPPED TO SDR, HDR · TONE-MAPPED, and for captions NO CUES, NOT SUPPORTED, UNDEFINED and UNKNOWN CODE. One function in `crates/ui/src/caution.rs` holds the list. NONE, NO AUDIO, real values, the "~" mark and "--" in live mode or the Empty state keep their normal color. A caution value adds no entry to the alarm sidebar; only the states in the table above do.

### 9.1 Fault events

Five faults have a place in time: CH n CLIP, TRUE PEAK, FRAMES MISSING IN FILE, PLAYER DROPPED FRAMES and DECODE ERROR. CH n NO SIGNAL has no event. The NO SIGNAL of a stream that stops (section 5.8) is an event. PLAYER DROPPED FRAMES has the level Info: it is a fact of this play, not a fault of the file. It has no mark on the timeline, no annunciator, and the sidebar lists it after the cautions. A seventh event, NOT IN TARGET, is a caution of the loudness target (6.2), not a fault of the file. Each one is an event with a kind, a level, its data, a start and an optional end. The sidebar and the timeline draw the same events.

- **Data.** The channels, the highest peak (dBFS for a clip, dBTP for a true peak) and a frame count. A true peak names the loudness source: the track, or the monitor pair.
- **Range.** Adjacent frames of one fault join into one event. A clip joins while each frame follows the last (the tap's frame counter) and ends at the first frame below -0.1 dBFS. A lost frame ends a range. A loop or a seek back that plays a range again joins it to the range it repeats, so the range shows once and the count does not grow. Decode errors less than 0.5 s apart join. Player drops join until 1 s of playback passes with no new drop. A track with holes in more than a tenth of its gaps, or with gaps that are not whole frames, is VFR and has no FRAMES MISSING IN FILE events, except for media that ends too early. A seek ends the open ranges of the meters.
- **Open range.** A fault that is still active has no end. TRUE PEAK stays open until RESET, because the tool reports a running maximum.
- **Time.** Seconds in the file's time base, the same value as the playhead. In live mode, the live clock (7.11). A panel prints it as file timecode, or as time from zero when the file has none.
- **Occurrences.** The view model also holds the events grouped by kind and channel set. Each group has a count, the first start and end, the highest peak and the total frames, in order of first start. The clips of ANALYZE FILE replace the live clips that overlap them (within 0.25 s on the same channel). RESET and the next open clear the events.

The sidebar (section 7.4) draws the occurrences. The timeline ranges that draw the events are separate work.

A file or live input with no audio is not a fault. The meter area shows the grey note "NO AUDIO" (section 7.5).

A read error during playback puts the session in Failed and runs the release steps, so the file handle is free even after an error. mpv takes a read error as the end of the file. So when a forward play stops or wraps before its end, or mpv reports a read fault, AnyPlay reads up to 16 MiB of the file from the place where play stopped, on its own thread. An error gives CANNOT READ FILE. A file that reads stays open: it is cut or damaged.

### 9.2 Crash log

A crash shows nothing in the window: the process is gone. It leaves files that the operator can send with the report. The settings panel has no control for this.

| OS | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\AnyPlay\crash` |
| macOS | `~/Library/Logs/AnyPlay` (Console shows it under Log Reports) |

- A Rust panic writes `crash-<time>-<pid>-<n>.log`: the message, the source location, a backtrace, the AnyPlay version, the OS and architecture, the thread and the name of the open file.
- On Windows, a native crash (for example in FFmpeg or libmpv code) writes a minidump `crash-<...>.dmp` and a `.log` with the exception code, the same header and the dump's name. The handler runs in the process (`SetUnhandledExceptionFilter` and `MiniDumpWriteDump`); it starts no child process. macOS writes its own `.ips` report for a native crash.
- Each mpv core writes `mpv-<pid>-<n>.log` to the same folder, with its own number `n`, at level `v` or more. A clean close deletes it, so the file is only there after a crash. An RTSP or RTMP stream writes no such file, because the log would hold the address of the stream.
- The folder keeps the newest 10 `.log` files and the newest 10 `.dmp` files and deletes older ones.

## 10. Resource lifecycle

### 10.1 What a session owns

- one mpv core and its render context
- the textures of the picture ring, only during a backward play that uses it (7.12)
- the loopback UDP sockets of the audio tap, each with a reader thread
- for an SRT stream, one receiver thread and its socket
- zero to two job child processes
- the header probe child process, then the read of the color tags (4.1), each for at most 5 seconds
- probe results and job results in memory

### 10.2 Release steps

Close, open-over, window close, device loss and read error all run the same steps in this order.

1. Kill every child process of the session and wait for each to exit.
2. Tell mpv to stop. Free the render context on the GL thread.
3. Destroy the mpv core. This closes the file handles and ends the tap.
4. Stop the reader threads of the tap and close their sockets.
5. Drop probe and job results.

The UI shows the Empty state as soon as step 1 starts. Steps 3 and 4 run on a release thread so that a slow share cannot freeze the window. The SRT receiver of a stream is told to stop before step 2, and its thread is joined on the release thread, because a connect can take 3 s. The header read of a photo and the read check of section 9.1 cannot be stopped, so they end on their own threads, and the window does not wait for them. At window close, the process waits up to 2 seconds for these threads, then exits.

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

Reference machine: an M-series MacBook, local SSD. `cargo xtask bench` measures these on that machine (ticket 050), except the rows that name a test or a check by hand, and three more. The header probe has the long test `header_probe_large_file`. The meter delay has `tap_alignment_under_50ms`, which needs an audio device. The 150 ms of the 1080p H.264 scrub has no measurement yet. No CI job runs `bench`. CI runs the long tests and the package size check, on macOS and Windows.

| Item | Budget |
| --- | --- |
| Launch to window | 700 ms |
| Idle CPU, Empty state | Under 1% of one core. No repaint without input |
| CPU, stopped on a frame | Under 2% of one core |
| RSS, Empty state | 130 MB in a 1440 x 900 window on a Retina display. A maximized window uses more, in proportion to its pixels. A bare eframe GL window of the same size measures 104 MB, of which 99 MB are window buffers (IOSurface). AnyPlay's own share is about 12 MB |
| RSS, 1080p H.264 playing with 16 channels | 300 MB |
| RSS, UHD HEVC 10-bit or UHD ProRes 422 HQ playing | 700 MB |
| Open to first frame, 1080p H.264, local | 500 ms |
| Open to first frame, UHD HEVC 10-bit or UHD ProRes 422 HQ, local | 1000 ms |
| Open to first frame, SMB share | 2000 ms. Measured by hand, not in CI |
| Header probe, local | 300 ms |
| Scrub, 1080p H.264 | New frame within 150 ms of pointer movement |
| Scrub drag, 1080p H.264, one keyframe in 250 frames | Over 3 new pictures a second, no gap above 1.5 s, and the exact picture within 2.5 s of the release, on a loaded runner. `scrub_updates_the_picture_during_the_drag` |
| Scrub drag, UHD H.264, one keyframe in 250 frames, SPEED | No gap above 2.5 s in a 2 s drag. `cargo xtask bench` row "Scrub drag, UHD long GOP, worst gap" |
| Backward play, 1x, 2x and 4x, 30-frame GOP | Over 10 new pictures a second, no gap above 500 ms. `backward_play_frame_interval_is_even` |
| Backward play, 1x, UHD all-intra (ProRes 422 Proxy) | At least the file rate. `backward_play_rate_all_intra` |
| Backward play, 1x, HD H.264, one keyframe in 250 frames | At least 24 pictures a second on the reference Mac, in `cargo xtask bench`. UHD is recorded. `backward_play_rate_long_gop` |
| Kept pictures of a backward play | 384 MiB of video memory, 0 after it ends. `the_ring_frees_its_textures_when_it_ends` |
| Scrub, UHD ProRes 422 Proxy, SPEED | Worst of 200 steps under 200 ms. The figure is a first estimate: set it from the first run on the reference machine |
| Meter delay against sound | Under 50 ms |
| Live latency, camera to screen | 150 ms, target 100 ms, with or without a paired audio input. `cargo xtask bench` measures it with a stand-in camera that starts 500 ms before the first draw. The camera pointed at a stopwatch is a check by hand |
| Scope update, UHD frame | 4 ms to reduce and bin one frame for the slowest of the four scopes, plus 2 ms for each other scope that is on (10 ms for all four), release build. `cargo xtask bench` measures both. The frame rate of 4K playback with a scope on screen is a check by hand on the Mac |
| Package size, unzipped | 60 MB target for each platform. CI fails above 80 MB. The Windows MSI size is printed, not gated |

Player drops do not count while a seek or scrub is active, or for 500 ms after it (`DROP_SETTLE_S`): the decoder catches up after a seek. They also do not count while the window is hidden, or for 500 ms after it, because nothing takes the frames then.

The demuxer cache is limited to 64 MB forward and 16 MB back so that a 200 GB file costs the same RAM as a small one.

UHD 60 fps 10-bit HEVC with software decode can drop frames on the reference machine. This is allowed. PLAYER DROPPED FRAMES shows it, and the operator can turn on hardware decode. The spike records the measured frame drops.

## 12. Display of colour

- AnyPlay honours the colour tags of the file.
- If a tag is not set, mpv selects a value by its own rules (from resolution), and the COLOR tab shows that value with ASSUMED.
- If the container and the bitstream disagree, the decoder decides, and the COLOR tab shows both values and the one in use.
- The operator can put a value over each tag for the open source (7.8). It is a caution while it is in use.
- The display ICC profile is not applied. There is no setting for it.
- HDR (PQ or HLG) is tone-mapped to SDR, with the "HDR · TONE-MAPPED" tag in the COLOR cell of the fact strip. HDR output to an HDR display is out of scope.
- The picture is never stretched. Non-square pixels follow the aspect in the file.

## 13. Packaging

- macOS: `AnyPlay.app` with the binary, libmpv, the shared FFmpeg libraries, `ffprobe` and `ffmpeg` in the bundle. `Info.plist` has `NSCameraUsageDescription`, `NSMicrophoneUsageDescription`, `NSLocalNetworkUsageDescription` and `NSBonjourServices` (`_ndi._tcp`). The build signs the bundle ad hoc.
- Windows: a zip with one folder that holds only `AnyPlay.exe`, `runtime\`, `licenses\` and `docs\`. `runtime\` has `libmpv-2.dll`, the shared FFmpeg DLLs, `ffprobe.exe` and `ffmpeg.exe`; `licenses\` has the license texts, the third-party notices and `SOURCES.txt`.
- The Windows exe delay-loads `libmpv-2.dll`. Before the first libmpv call it adds `runtime\` to the DLL search and loads libmpv from there, so the FFmpeg DLLs resolve from the same folder. If a file is missing or does not load, AnyPlay shows a box that names the file and stops.
- AnyPlay finds `ffprobe` (and `ffmpeg` beside it) in this order: the setting, `ANYPLAY_FFPROBE`, `runtime\` beside the exe, beside the exe, `target/deps` of a dev checkout, `PATH`.
- Windows: an MSI (WiX Toolset v5) beside the zip that installs the same files, nothing more. It installs per user to `%LOCALAPPDATA%\Programs\AnyPlay` with no admin prompt by default; "all users" installs to `C:\Program Files\AnyPlay` and needs admin. It adds a Start menu shortcut, and a desktop shortcut only when the operator ticks it. A newer MSI replaces an older one (one fixed UpgradeCode). Uninstall removes every installed file and the shortcuts, and keeps the settings file (`%APPDATA%\AnyPlay`) and the crash logs (`%LOCALAPPDATA%\AnyPlay\crash`). The MSI is not signed.
- Documentation: `site/docs` has the operator documentation in Markdown, and `site/` builds it as a website and as an offline copy (`cargo xtask docs`, which needs Node). The package has the offline copy, in `Contents/Resources/docs` on macOS and in `docs\` on Windows, and HELP opens its `index.html` (section 7.12). It opens and searches from `file:` and loads nothing from the network. The fast group checks that each shortcut, setting and alarm in the code has an entry.
- Open With: AnyPlay is in the Open With menu of Finder and Explorer for the extensions in `packaging/open-with.txt`, which are the extensions of the OPEN FILE dialog without `ps`. It is never the default app. On macOS, `Info.plist` lists them in `CFBundleDocumentTypes` with role Viewer and `LSHandlerRank` Alternate, and declares no type of its own. On Windows, the MSI writes `Applications\AnyPlay.exe\SupportedTypes`, the ProgID `AnyPlay.Media` and `.<ext>\OpenWithProgids` under `HKCU\Software\Classes` (`HKLM` for an all-users install), never the default value of an extension key, and uninstall removes them. The zip registers nothing, so Open With on Windows needs the MSI.
- There is one copy of FFmpeg in the package. libmpv, ffprobe and ffmpeg all link to the same shared libraries (ADR 0005).
- A binary that Terminal starts gets Terminal's camera permission. The packaged app must be checked on its own (ticket 054).

### 13.1 Where the settings live

AnyPlay keeps one settings file, `settings.json`, and a `LUTs` folder beside it. It looks for their folder in this order (ADR 0015):

1. `ANYPLAY_CONFIG_DIR`, for tests.
2. A folder named `AnyPlay Data` beside the app (beside `AnyPlay.app` on macOS, beside `AnyPlay.exe` on Windows), or one folder up from there. The operator makes this folder, by hand or with MAKE PORTABLE (section 7.12); AnyPlay never makes it without a press. With it, a copy of AnyPlay on a USB drive or a share keeps its own settings and LUTs. On macOS the app must not be translocated, so step 2 of the packaged-app check (remove the quarantine flag) comes first.
3. The OS folder: `~/Library/Application Support/AnyPlay` on macOS, `%APPDATA%\AnyPlay` on Windows.

MAKE PORTABLE puts the folder beside `AnyPlay.app` on macOS and beside the folder that holds `AnyPlay.exe` on Windows. So a drive with `AnyPlay Data`, `AnyPlay.app` and `AnyPlay-<version>-windows-x64` at its top has one set of settings for both, and a new Windows version finds it too. Windows that are already open keep their folder until they close. To stop, the operator removes the folder.

The file has two parts. The top level holds the values that go with the file. `computers` holds one section for each computer, under a hash of the computer's identity:

| Goes with the file | Stays with each computer |
| --- | --- |
| Play on open, alpha background, alpha view, scrub, smoothing, ballistics, theme, captions, loudness target and its CUSTOM values, recent streams, the `LUTs` folder, the LUT slots | Hardware decode, audio output, card output, plugins, right column width, meter height, workspace, cameras, recent files |

A new setting goes in one of the two parts. A device, a path, a screen size or an installed program is for one computer; any other choice goes with the file. A file from before has everything at the top level: the first computer that saves it takes those values into its section. A save changes only the values that this version knows, so the settings of a newer version stay in the file. It also changes only the values that its own window changed, so opening a file does not revert what another window saved (ADR 0007). Windows that save in the same moment save one after the other: each holds a lock on `settings.json.lock`, an empty file beside the settings file, from its read to its write. A window waits for the lock for 0.5 s at most, and then, or where no lock can be made, it saves without it.

A damaged file gives the defaults. Before the next save, AnyPlay renames it to `settings.json.bad`, beside the settings file, and an older `settings.json.bad` goes away.

A LUT slot (7.12) that holds a file directly in the `LUTs` folder is saved by file name, so it works when the drive letter or the mount changes. Any other file is saved by its full path. The slots go with the file, so a slot with a full path works only on a computer that has a file there.

`lut_slots` holds the files. A slot that holds the factory LUT of another slot is null there and has its name in `lut_slot_builtins`, so an older version keeps that key and shows the slot's own factory LUT. A file in `lut_slots` wins over `lut_slot_builtins`.

The crash logs stay in the OS folder of section 9 in every case. The settings file is the only saved state; there is no settings editor besides the SETTINGS panel.

## 14. Test evidence

| Layer | What | Where it runs |
| --- | --- | --- |
| Unit | Parsers, timecode math, meter model, colour mapping, filter strings, device URLs | Fast group, macOS and Windows CI |
| UI | egui_kittest tests for each region, the drop overlay, the fault strip, the label word check, the theme against DESIGN.md | Fast group, macOS and Windows CI |
| Media | Header probe, jobs, player and tap against generated media. Loudness and true peak within 0.1 of ffmpeg's ebur128 values. Sine levels within 0.1 dB | Long group, macOS and Windows CI, with no window |
| Release | `release_loop`, 50 cycles | Long group, macOS and Windows CI |
| Backward play | The gate on a stand-in with a clock and a decode speed that the test sets. Frame order and frame numbers of the picture ring on a real core | Fast group, and long group on macOS and Windows CI |
| Backward play, the app's own paint | Each kept picture against an exact seek with the LUT, captions, view aids, scopes and alpha. The speed on real hardware is a check by hand, `backward_play_by_hand` | Long group on macOS CI. By hand on the Mac |
| Window | Real window with the mpv picture, drop, keys | macOS, by `cargo xtask bench` and by hand. CI runs it on macOS if the runner gives a GL context |
| Packaged app | Camera and microphone permission, launch from Finder, size | By hand on macOS (ticket 054) |
| Windows package | Folder layout, every import resolves, `--version` and the bundled ffprobe from another path with a clean `PATH`, the start box when `runtime\` is gone, MSI install, upgrade and uninstall for the current user | Long group, Windows CI. The step that opens a picture reports a skip on a runner with no GL context |

Windows statement: the dev machine is a Mac. CI is the only Windows evidence, and CI runners have no GPU and no camera. On Windows, the logic, the player without a window, the release loop and the package (zip and MSI) are tested. The window, the mpv picture in the GL context, drag and drop, the meters with a real audio device, and cameras are unverified until a person runs the checklist in `docs/VERIFICATION.md` on a Windows PC.

Test media is generated by `cargo xtask gen-media` and is not in git (ADR 0010). The set: a sine at a known dBFS, 16 mono tracks with one silent, clipped audio, a 5.1 track, files with missing colour tags and with wrong colour tags, a VFR file, AVI, ProRes, 10-bit HEVC with HDR side data, MXF, drop-frame timecode, and a truncated file.

## 15. Out of scope for v1

- Pass or fail presets (v1.1). v1 shows values and the operator judges.
- In, out, take and star metadata editing (v1.1, not designed).
- A Linux package, and cameras and hardware decode on Linux. The Linux build is experimental (section 2).
- Code signing, notarisation, a macOS installer, auto-update. The Windows MSI is in v1 and is not signed.
- Playlists.
- Vendor binary metadata.
- HDR output.
- Codecs outside section 2 (AV1, MPEG-2 and others).
- Image sequences.
- Network streams other than SRT, RTSP, RTMP and RTMPS (for example HLS and DASH; NDI is section 5.7), and RTSP or RTMP sign-in other than a user and password in the URL.
- Recording from a camera.
- Audio scrub and audio during backward play.
- More than one session in a window.

## 16. Open questions

Each line gives the assumption that the spec uses until someone answers.

1. Typical audio layouts. Assumed: both multi-mono MXF (up to 16 mono tracks) and multichannel MOV. Both are in the test media.
2. Heaviest file. Assumed: UHD 60 fps 10-bit HEVC and UHD ProRes 422 HQ on an M-series laptop. The budgets in section 11 use these.
3. Where files live. Assumed: local disk and SMB share, up to about 200 GB. SMB timing is measured by hand.
4. Windows tester. Unknown. Until someone is named, the Windows GUI is unverified and the release notes must say so.
5. Distribution. Assumed: a zip on the internal file share (and an MSI beside the Windows zip), no signing. macOS Gatekeeper will block a downloaded ad-hoc app until the operator clears the quarantine flag, and Windows SmartScreen can warn about the unsigned MSI and exe. The verification checklist gives the steps. Is that acceptable for operators?
6. Play on open. Assumed: off, so that a file never makes sound before the operator presses PLAY.
7. Settings location. Answered: the OS config folder, or `AnyPlay Data` beside the app or one folder up when the operator makes it (section 13.1, ADR 0015). Crash logs stay in the OS folder.
8. STE review. Assumed: the label table in section 7.13 is enough for the build, and one person checks it against the ASD-STE100 dictionary before release. Who?
9. Design gaps. Section 7.14 lists seven places where this spec needs something that DESIGN.md and the mock do not show or define differently. Assumed: the "build as" column.
10. More than one file in a drop. Assumed: the first file opens and the others are ignored with a message.
11. NO SIGNAL and CLIP levels. Assumed: -90 dBFS for 2 seconds, and -0.1 dBFS. Confirm against house practice.
12. Cameras to support. Assumed: any UVC camera that gives raw YUV or MJPEG. Which models do operators use, and do any need a fixed mode?
13. Intel Mac. Assumed: built if cheap, not tested, not a release gate.
14. Audio codecs. Assumed: the list in section 2. Is anything else recorded in house (for example Dolby E)?
