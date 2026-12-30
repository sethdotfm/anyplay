# Header probe on open, everything else is a job

Status: accepted

## Context

Operators open many files and often close one within seconds. Files can be 200 GB on an SMB share. Any work that reads the whole file on open wastes I/O, slows the first frame and holds the file after the operator has moved on.

## Decision

Open runs only two things: the mpv load and one ffprobe header read with a size limit and a 5 second timeout. After the header, a file that can state its color tags two times gets one more read: the first picture of the video track, one packet, with the same timeout. It gives the tags of the container and of the bitstream apart, and it never reads the whole file.

Anything that reads the whole file is a job that the operator starts: the packet scan (bitrate graph, keyframe interval, exact frame count and numbers) and the loudness scan. One menu item, ANALYZE FILE, starts both. A job is a low-priority child process, shows progress, can be cancelled, and dies on close.

Values that are cheap but not exact are shown and marked: the frame number has a "~" mark, and the frame rate type says VFR LIKELY.

## Consequences

- The first frame does not wait for stats.
- Some fields say "NOT IN HEADER" (per-track bitrate in MKV, for example) until the operator runs a job.
- HDR mastering values that are only in the bitstream come from the first frame that the player decodes, not from an extra probe pass.
- Results of the jobs are labelled MEASURED so that the operator can tell them from header values.
