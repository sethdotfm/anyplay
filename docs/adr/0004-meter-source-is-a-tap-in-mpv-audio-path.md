# Meter source is a tap in mpv's audio path

Status: accepted after spike 001, with UDP as the transport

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
- `ebur128` cannot forget old sound, and a restart of its graph makes mpv seek and read from the last keyframe. So the loudness stage only gives momentary and short-term loudness and the true peak of each 100 ms, and AnyPlay makes INTEGRATED (the gated mean of the 400 ms blocks, ITU-R BS.1770) and TRUE PEAK from them. Their start can then move without a restart.
- The reader must always drain the pipe. A stalled reader would stall mpv's audio.
- The Windows named pipe can only be proved in CI with a null audio output until a person tests on a PC.

## Spike 001 result

See `spike/RESULTS.md` for the exact option strings.

- The tap works through libmpv: peak error at most 0.0021 dB on 16 and 32 channels, `-inf` on a silent channel, clip flagged by peak, `Flat_factor` and `Peak_count`.
- `ametadata file=` is block-buffered. A FIFO, a regular file and stdout all deliver in bursts about 1 s apart, which is too late. The transport is UDP to 127.0.0.1 instead: `file=udp\\://127.0.0.1\\:PORT`. The reader binds the port, treats datagrams as one byte stream and reassembles records. This replaces the FIFO and the Windows named pipe.
- FFmpeg sends a datagram only when 1472 bytes have come, so the last records of a file stayed in its buffer. Each UDP record now ends with a mark and 1472 bytes of fill: the record goes out at once, and the parser does not wait for the next one.
- UDP never blocks mpv: a slow reader loses datagrams, it does not stall audio. The reader counts gaps in `frame` numbers and reports them.
- Values lead `time-pos` by 250 to 500 ms. The reader keeps a ring buffer keyed by pts, and the UI shows the record nearest the playback position.
- Put `ametadata` after `astats` and before `ebur128`: `ebur128` re-blocks to 100 ms frames.
- Amerge of mono tracks without a layout: use `channelmap=...:channel_layout=16c` (or the count), not `aformat=channel_layouts=0xFFFF`.
- `af set lavfi=[pan=...]` at run time changed the monitor pair without breaking the metadata stream.
- Still open: behaviour on seek, sync against video, a real MXF, and Windows.
- Measuring stages sit on `asplit` branches that end in `anullsink`, in `lavfi-complex` and in `af`, so no measuring filter is in the audible path. Checked on mpv 0.42 with a file of video, stereo, 5.1 and mono tracks: video plays, `af set` at run time works, every port delivers. Lead over `time-pos` with CoreAudio had a median of 181 ms (range 155 to 205 ms), against 250 ms for the inline graph of the spike. With a null output the branch runs ahead of the audio and the median lead is 536 ms, so the model queue must hold about a second. Records of the loudness stages no longer carry stale `astats` keys. `crates/meters/src/graph.rs` builds these strings.
