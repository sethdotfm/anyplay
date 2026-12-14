# Meter source is a tap in mpv's audio path

Status: proposed, spike 001 must prove or reject it

## Context

The meters must show every channel of every audio track (up to 32), plus EBU R 128 loudness and true peak, in time with the sound. They must work for a camera, and a live device cannot be opened twice. A second decoder also costs CPU and RAM and holds a second file handle that close must release.

## Decision

Preferred design: one decoder, measured inside mpv.

1. `lavfi-complex` merges all audio tracks into one stream (`amerge`). Tracks with a stereo or surround layout pass through `ebur128=metadata=1:peak=true` before the merge.
2. After the merge, `astats=metadata=1:reset=1` with only peak and RMS for each channel.
3. `ametadata=mode=print:file=<pipe>` writes the values and the pts of every audio frame to a pipe: a FIFO on macOS, a named pipe on Windows.
4. The `af` chain, which can change at run time, holds a `pan` filter for the monitor pair, solo and mute, then a second `ebur128` and `ametadata` for the monitor pair.
5. A reader thread parses the pipe into a queue. The app shows each entry when mpv's `audio-pts` reaches its pts, and it applies every entry up to that time to peak hold and CLIP, so no value is lost between screen frames.

The measuring stage is in `lavfi-complex` and the monitor stage is in `af` so that a solo or mute change does not reset the per-track loudness.

Fallback if the spike rejects the design: a second `ffmpeg` child process decodes audio from the playhead with the same filters and writes the same text format to its stdout. AnyPlay restarts it on every seek. Live mode then has meters only if the device audio can be read another way, which is an open problem.

Second fallback, for the pipe only: if a named pipe does not work on Windows, `ametadata` writes to a temporary file that the reader follows and that close deletes.

## What the spike must answer

- Does a 16-mono-track MXF play in sync with this graph, and what is the CPU cost?
- Do the pts values in the pipe match `audio-pts` closely enough for a 50 ms meter delay?
- Does a change of `af` leave the `lavfi-complex` state alone?
- What happens to the graph on seek, and how long is the audio gap when `lavfi-complex` is set after load?
- Does mpv block if the reader is slow, and does destroy unblock a writer cleanly?

## Consequences

- One parser serves the tap and the loudness scan, because both produce `ametadata` text.
- Integrated loudness during playback counts from the last seek or reset. The UI label says so, and the loudness scan gives the whole-file value.
- The reader must always drain the pipe. A stalled reader would stall mpv's audio.
- The Windows named pipe can only be proved in CI with a null audio output until a person tests on a PC.
