# 149 Decode NotchLC alpha, and say when a NotchLC file is too heavy to play live

## Goal

The operator can open NotchLC files with real alpha, and when a NotchLC file cannot decode in real time on this machine, AnyPlay says so instead of only counting player drops.

## What the operator sees

Two real show files the operator holds outside the repo. They are client media: their names and their content stay out of git, issues, CI and upstream bug reports. Here they are file A and file B.

- File A plays but lags. On Windows the sidebar showed PLAYER DROPPED FRAMES, 185 frames from 00:00:01:05.
- File B does not play and shows DECODE ERROR.

## Findings (2026-12-17, M1 Pro, 8 cores)

| | File A | File B |
| --- | --- | --- |
| Frame | 7680x2160, 59.94 fps | 7680x3400, 23.976 fps |
| Bit rate | 6.26 Gb/s (783 MB/s) | 5.17 Gb/s (646 MB/s) |
| Packet | LZ4 (format 1) | LZ4 (format 1) |
| Alpha | All opaque: decoder fast path | Real alpha plane |
| FFmpeg 9.1 | Decodes | Every frame `Invalid data` |

- The local `target/deps/macos-arm64` FFmpeg has no `notchlc` decoder at all. It is older than the 091 wide build. Rebuild deps before you test.

File B (decode error):

- Upstream FFmpeg 9.1 (Homebrew) fails on all 360 frames, so this is an FFmpeg gap, not our build.
- The packet header and LZ4 payload are fine. A Python port of `notchlc.c` checks decompresses to the exact size and passes every header check.
- It fails in the alpha block loop of `decode_blocks`. FFmpeg reads the alpha control table at `a_control_word_offset`. In both files that field equals `uv_data_offset`, so FFmpeg reads UV data as alpha control words. 17 % of the 2-bit modes are 3, which is invalid, and 99.6 % of the block offsets point past `data_end`.
- File A never reaches that code. Its alpha is all opaque (`uv_count_offset == a_control_word_offset`), so the decoder fills alpha with 4095 and skips the table.
- The layout that fits both files: the field FFmpeg calls `a_data_offset` is the UV data size. UV data starts at `uv_data_offset`. In file A it ends exactly where the Y data starts. In file B a block of exactly `a_count_size` bytes (3,438,664) sits between UV end and Y start (19,022,000 to 22,460,664). That block is the alpha data. Its first 817,920 bytes (one 8-byte word per 16x16 block) are zero, which fits a transparent top edge.

File A (lag):

- `notchlc` has frame threads. Decode alone, 240 frames: 1 thread 26.5 s (9 fps), auto threads 5.2 s (46 fps). The file needs 59.94 fps. So an M1 Pro cannot decode it in real time even before upload, and a Windows machine with fewer fast cores will do worse.
- AnyPlay sets no decoder thread option, so mpv uses auto threads. There is nothing to turn up.
- Disk: the file needs 783 MB/s sustained. On Windows the operator ran from a USB drive (D:). Check the drive's read rate too.
- HARDWARE DECODE cannot help: NotchLC has no hardware decoder. See 147 for the wrong hint.

## Design

File B:

- Patch the FFmpeg `notchlc` decoder in `deps/` to read the alpha layout above. Work out the table format from the bytes at `uv_data_offset + a_data_offset` (the 8-byte words per 16x16 block, then the data). Check the result by eye on file B (the edges of the art should be soft, and the top rows clear).
- Until that patch works, decode the color planes and fill alpha with full opaque, with a caution ALPHA NOT DECODED, instead of failing the whole frame. The operator can then still check the picture.
- Offer the patch upstream with a sample we can share: ask the operator for a short NotchLC file with alpha made from non-client art.

File A:

- Measure the decode rate in the first seconds of play (decoded frames per second against the file's rate). When it stays below the rate, show a caution on the PLAYER DROPPED FRAMES entry, for example `DECODE TOO SLOW FOR REAL TIME`, with the measured rate. Pick the words with the ASD-STE100 rules.
- Note in SPEC section 2 that NotchLC decodes on the CPU only, with the measured rate for an 8K-wide 60 fps file on the reference Mac.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `deps/` (the `notchlc` patch)
- `crates/app/src/session.rs` (the decode rate check), `crates/app/src/faults.rs`
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `crates/app/tests/codecs.rs`
- `docs/SPEC.md` section 2 and the fault table

## Depends on

143 (NotchLC row and sample). 147 for the hint on the same entry.

## Parallel with

146, 148.

## Acceptance tests

- `notchlc_alpha_layout_reads_the_alpha_block` (unit test in the patched decoder, or a long test with a shareable alpha sample)
- `notchlc_alpha_failure_keeps_the_picture` (long)
- `slow_decode_shows_a_caution_with_the_rate`
- Manual: File B plays on the Mac and on Windows with no DECODE ERROR and with soft edges in its alpha. File A shows the slow decode caution on a machine that cannot keep up. Record the machine and the numbers in the commit.
