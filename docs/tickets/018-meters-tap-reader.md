# 018 Meters: tap pipe and reader thread

> Transport update from spike 001 (ADR 0004): the tap uses UDP on 127.0.0.1, not a FIFO or named pipe. Read every "pipe" in this ticket as that UDP socket. Exact option strings: `spike/RESULTS.md`.

## Goal

Create the pipe that mpv writes to (FIFO on macOS, named pipe on Windows), read it on a thread into a bounded queue of `TapFrame`, and shut down cleanly.

## Owns

- `crates/meters/src/pipe.rs`, `crates/meters/src/pipe_unix.rs`, `crates/meters/src/pipe_windows.rs`

## Depends on

012, 015

## Parallel with

013, 014, 019 to 021, UI tickets.

## Acceptance tests

- `pipe_round_trip`: A writer thread writes the fixture text. The reader delivers the same frames.
- `pipe_reader_ends_on_writer_close`: The thread ends within 100 ms after the writer closes, and the pipe is removed.
- `pipe_open_does_not_block`: Creating the reader returns before any writer exists.
- `pipe_drop_without_writer`: Dropping the reader when no writer ever opened ends the thread within 100 ms.
- `pipe_never_stalls_writer`: With a full queue the reader keeps reading and drops the oldest frames, and counts the drops.
- `pipe_unique_name`: Two readers in one process and readers in two processes get different pipe names.

## Notes

- The reader must drain at all times. A stalled reader stalls mpv's audio.
- If the spike or CI shows that the Windows named pipe fails with FFmpeg's file output, switch Windows to the temporary file of ADR 0004 and keep the same tests.
