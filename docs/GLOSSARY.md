# AnyPlay

The words that the AnyPlay team uses for media verification. Each word has one meaning. UI text, code names and documents use these words.

## People and modes

**Operator**:
The person who uses AnyPlay to verify media.
_Avoid_: User, viewer

**File**:
The media source on disk.
_Avoid_: Clip, media, asset

**Session**:
One open file or one open camera in one window, from open to close.
_Avoid_: Document, project

**File mode**:
A session whose source is a media file.

**Live mode**:
A session whose source is a camera.
_Avoid_: Capture mode, monitor mode

**Window**:
One AnyPlay process with at most one session.
_Avoid_: Instance, tab

## Sources

**Camera**:
A UVC video device that the computer sees.
_Avoid_: Webcam, capture device, video input

**Source**:
Anything that live mode opens: a camera, a card input or an NDI source. The CAMERA panel calls its picker DEVICE.

**Audio input**:
A UAC audio device that the computer sees.
_Avoid_: Microphone, sound card

**Pairing**:
The operator's choice of which audio input goes with a camera.

**Track**:
One video or audio stream in a container.
_Avoid_: Stream (in UI text), essence

**Channel**:
One mono audio signal. A track has one or more channels. AnyPlay numbers channels across all audio tracks, from 1.
_Avoid_: Track (for a mono signal), leg

**Active track**:
The audio track, or ALL TRACKS, that plays and that the tap measures. With one track active its channels count from 1; with ALL TRACKS they count across all tracks.
_Avoid_: Selected track, current track

**Container**:
The file format that holds the tracks (MOV, MP4, MKV, MXF, AVI).
_Avoid_: Wrapper, format (alone)

**Caption track**:
A track of timed caption or subtitle text or images: embedded CEA-608/708, a container track, or a sidecar.
_Avoid_: Subtitle track, CC (alone)

**Cue**:
One timed caption in a caption track. The CAPTIONS tab lists the cues of the selected track.
_Avoid_: Subtitle, event, line

**Sidecar**:
A caption file next to the media file, with the same base name (`.srt`, `.vtt`, `.ass`, `.scc`).
_Avoid_: External subtitle, companion file

## Reading the file

**Header probe**:
The read of container and track headers that gives the stats, the colour tags and the metadata without reading the media data.
_Avoid_: Scan, analysis

**Job**:
Work that reads the whole file, or the range from IN to OUT. The operator starts the jobs with ANALYZE FILE (and ANALYZE RANGE) and can cancel them.
_Avoid_: Task, background process

**Packet scan**:
The job that reads every packet header to give the bitrate graph, the keyframe interval, the exact frame count and the exact frame numbers.
_Avoid_: Index, bitrate analysis

**Loudness scan**:
The job that decodes all audio in the file to give whole-file loudness and peak values.

**Approximate**:
A value computed from time and frame rate, not from a packet scan.
_Avoid_: Estimated, rough

## Audio

**Audio tap**:
The point in the playback audio path where AnyPlay measures every channel.
_Avoid_: Probe, sniffer

**Sample peak**:
The largest absolute sample value in a period, in dBFS.

**True peak**:
The largest value of the reconstructed signal between samples, in dBTP, measured as in ITU-R BS.1770.

**RMS**:
The root mean square level of a channel over 300 ms, in dBFS.

**Peak hold**:
The mark that stays at the highest recent sample peak for 2 seconds.

**Momentary loudness**:
EBU R 128 loudness over 400 ms, in LUFS.

**Short-term loudness**:
EBU R 128 loudness over 3 seconds, in LUFS.

**Integrated loudness**:
EBU R 128 gated loudness from the last reset to now, in LUFS. Only a loudness scan gives the value for the whole file.
_Avoid_: Programme loudness (unless from a loudness scan)

**Monitor pair**:
The two channels that the operator hears on the left and right outputs.
_Avoid_: Output pair, listen bus

**Channel strip**:
The three rows of buttons under the meters, SOLO, MUTE and MONITOR, one button for each channel in each row.
_Avoid_: Mode row

**Solo**:
To hear only the selected channels, on both outputs.

**Mute**:
To remove a channel from what the operator hears. Mute does not change the meters.

**Silent channel**:
A channel whose sample peak stays below -90 dBFS for 2 seconds of playback. The UI label is "NO SIGNAL".
_Avoid_: Dead channel, empty channel

**Clip**:
A sample peak at or above -0.1 dBFS. The word never means a file.
_Avoid_: Over, overload

## Picture

**Colour tag**:
A value in the file that says how to read the picture: primaries, transfer, matrix or range.
_Avoid_: Colour flag, colour metadata

**Not set**:
The file has no value for a colour tag.
_Avoid_: Unknown, unspecified, missing

**Assumed**:
The value that the player used because a colour tag is not set.
_Avoid_: Guessed, default

**Tone-mapped**:
An HDR picture that AnyPlay shows compressed to the SDR range of the display.

**Dropped frame**:
A video frame that the player did not show because decode or display was late.

**Alpha**:
The plane of a video track that gives the opacity of each pixel.
_Avoid_: Matte, transparency channel

**Fill**:
The picture of a track with alpha, shown over the alpha background.
_Avoid_: Foreground, colour pass

**Key**:
The alpha shown as grey: white where opaque, black where transparent.
_Avoid_: Matte, mask

**Alpha background**:
What shows behind the transparent pixels of the fill: checkerboard, black, white or grey.
_Avoid_: Backdrop (in UI text), canvas

## Time and transport

**Timecode**:
The hours, minutes, seconds and frames label of a frame, counted from the start timecode.

**Start timecode**:
The timecode of the first frame, read from the file. If the file has none, it is 00:00:00:00.

**Drop-frame**:
The timecode count for 29.97 and 59.94 fps that skips frame labels to stay near clock time. A semicolon before the frames shows it.

**Frame number**:
The count of video frames from the first frame, which is frame 0.

**Scrub**:
To move the playhead by a drag on the timeline.

**Frame step**:
To move the playhead by one video frame.

**Shuttle**:
To play forward or backward at a speed that the operator selects with J and L.

**Seek chain**:
A backward play in which each picture is an exact seek that follows the playhead.

**Picture ring**:
The kept pictures of a run of frames that a backward play shows in reverse.
_Avoid_: Frame cache, reverse buffer

**Playhead**:
The position in the file that the window shows.

## Display rules

**Dark cockpit**:
The rule that the normal state has no colour, so that colour always means an abnormal state.

**Caution**:
An abnormal state that the operator must know about. It shows in amber.

**Warning**:
An abnormal state that makes the result wrong or stops playback. It shows in red.

**Annunciator**:
A labelled light in the fault strip that shows one caution or one warning.
_Avoid_: Alert, notification, toast

**Fault strip**:
The row of annunciators in the top bar. It shows "NO FAULTS" when no caution or warning is active.
_Avoid_: Status bar, status strip

**Fault mark**:
A mark on the timeline at the time of a clip, a decode error or a dropped frame.

**Badge**:
A short tag on the picture or next to a value that names a state.

## Revision 2 of the UI

**Fact strip**:
The row under the top bar that shows the facts from the header probe that decide accept or reject: codec, frame size, frame rate, scan, color, audio, duration and bit rate.
_Avoid_: Info bar, badges

**Override**:
A value that the operator puts over a color tag for the open source. It changes the picture, not the file. AUTO takes it off.
_Avoid_: Force, correction

**Tag conflict**:
A color tag that the container and the bitstream state differently.
_Avoid_: Mismatch

**Range**:
The part of the file between the IN point and the OUT point. The operator sets it on the timeline. It is not written to the file and not read from it.
_Avoid_: Selection, region, clip

**IN point**, **OUT point**:
The start and the end of the range, set with the I and O keys or by dragging the caps above the timeline track.
_Avoid_: Mark in, mark out, in/out metadata

**Occurrence**:
One time that a fault happens: a frame or a span of frames with a start and an end. One sidebar entry groups the occurrences of one fault kind on one channel set.
_Avoid_: Instance, hit

**Caution value**:
A word that stands in place of a value, or that says the player supplied the value, such as NOT IN HEADER or ASSUMED. It shows in caution amber.
_Avoid_: Warning text, missing value

## Workspace

**Unit**:
A part of the main window that the operator can move: the alarms, PLAYBACK, the meters, the loudness cells, and each tab.
_Avoid_: Panel (in the UI), pane, widget

**PLAYBACK**:
The unit with the timeline (the input bar in live mode) and the transport band. It docks at the top or the bottom of the picture and always shows.
_Avoid_: Transport unit, control bar

**Workspace**:
Where each unit is: docked, floating or hidden, with the sizes.
_Avoid_: Layout (that is the channel layout of a track), arrangement

**Group**:
One or more units in one place of the workspace. A group of tabs shows one unit at a time.
_Avoid_: Tile, stack

**Dock side**:
Left, top, right or bottom of the picture, where groups are docked.
_Avoid_: Drawer, zone

**Floating unit**:
A unit in an OS window of its own, which belongs to the main window.
_Avoid_: Pop-out, undocked panel
