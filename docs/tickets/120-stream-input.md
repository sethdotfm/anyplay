# 120 Open SRT, RTSP and RTMP streams

## Goal

The operator opens a network stream (SRT, RTSP or RTMP) from the OPEN menu and checks it in live mode with the same clock, alarms and meters as a camera. A dropout shows as a NO SIGNAL alarm with its time range, and AnyPlay connects again by itself.

## Design

- FFmpeg build (`deps/versions.toml`, only the lines this ticket needs, on top of 091 to 093):
  - Demuxers `rtsp`, `rtp`, `sdp` and `flv` (RTMP carries FLV). `mpegts` is in 091.
  - Protocols `tcp`, `rtp`, `rtmp`, `rtmps`, `tls`, `libsrt`. The `udp` protocol is there already (meter tap).
  - TLS from the system, so no TLS library ships: `--enable-securetransport` on macOS, `--enable-schannel` on Windows. FFmpeg 9.1 has both; it has no Network.framework option.
  - `--enable-libsrt`. libsrt (MPL-2.0, GPL-compatible) is pinned in `versions.toml` by tag and commit and built by the deps scripts as a shared library, so FFmpeg and AnyPlay use one copy. libsrt needs a crypto library for the passphrase: mbedTLS (Apache-2.0), pinned the same way and linked static into libsrt. Size check of both in the commit message, against the 45 MB deps limit.
- SRT goes through AnyPlay's own receiver (new package `anyplay-stream`), not through FFmpeg's `libsrt` protocol. The receiver calls libsrt, feeds the transport stream to mpv through a read-only stream callback, and reads the SRT statistics (round-trip time, packet loss, retransmits), which FFmpeg's protocol does not give out. The passphrase then never goes into an mpv URL or an mpv log line.
- OPEN STREAM: a new item in the OPEN menu, after OPEN CAMERA. It opens an overlay (like the settings panel, not a permanent panel) with:
  - A URL field and a list of the recent URLs (at most 10, newest first, from the settings file).
  - For SRT: CALLER or LISTENER, LATENCY in ms (default 120), STREAM ID, and PASSPHRASE. The passphrase field is masked. AnyPlay never writes the passphrase to a log, the settings file, the crash log or a recent URL: a recent URL is stored with the passphrase removed, and the operator types it again. `srt://host:port?passphrase=...` in the field is read, and the passphrase moves to the masked field.
  - For RTSP: UDP or TCP (default TCP).
  - For RTMP: PULL from a server (`rtmp://server/app/key`), or LISTEN for one publisher (`rtmp://0.0.0.0:1935/app`, or the LISTEN choice).
  - OPEN and CANCEL. A URL that AnyPlay cannot read shows the reason under the field and does not close the overlay.
- Live mode: a stream is a live session (tickets 108 to 110). It uses the live clock of 109, the live fault path and the meters, and the low-latency mpv options of `LiveRequest`. Each protocol gets its own network timeout. A listener waits for the sender with no deadline and shows WAITING FOR SENDER; close cancels the wait.
- Reconnect: when the stream stops (end of stream, network error, no data for 5 s), the session stays open, the picture shows its last frame, and AnyPlay connects again after 1, 2, 4 and then every 8 s. The time from the stop to the first new frame is one NO SIGNAL alarm (warning, red, with the word) with its FROM and TO times from the live clock. A NO SIGNAL that is still running shows TO as NOW.
- Facts: the FILE tab, which is off for a camera, shows a STREAM group for a stream: PROTOCOL, MODE, REMOTE ADDRESS, BIT RATE (measured over the last second), and for SRT the ROUND TRIP, PACKET LOSS and RETRANSMITTED counts. The fact strip BIT RATE cell shows the measured bit rate, and its caption row shows the protocol (grey). Packet loss above zero in the last 10 s puts the caution value LOSS in the cell (yellow, with the word). No new permanent bar, row or panel.
- Labels go in `labels.rs` with approved words. Colors and sizes from `theme.rs`.

Source: operator request of 2026-12-16 (wave 11, area S11). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/stream/` (new package `anyplay-stream`: URL model, parser, passphrase masking, recent URLs, reconnect and statistics windows)
- `crates/player/src/srt.rs` (the libsrt receiver and its statistics), `crates/player/src/stream_cb.rs` (the mpv stream callback), `crates/player/src/stream.rs` (open a stream in mpv), the libsrt link in `crates/player/build.rs`, `crates/player/tests/stream.rs` and `stream_support/`
- `crates/app/src/stream.rs` (reconnect, NO SIGNAL events, the stream facts), the stream hooks in `crates/app/src/session.rs`, `mpv_player.rs`, `app.rs` and `settings.rs` (recent URLs), `crates/app/tests/stream.rs`
- `crates/ui/src/panels/stream_panel.rs` (the OPEN STREAM panel), the OPEN menu item in `top_bar.rs`, the stream status in `live_bar.rs`, the FILE tab rule in `tabs.rs`, LOSS in `caution.rs`
- `deps/versions.toml` (the stream lines and the `[srt]` and `[mbedtls]` tables), the libsrt and mbedTLS steps in `deps/*.sh`, the protocol and DLL checks in `xtask/src/deps.rs` and `package_windows.rs`, the SRT and Mbed TLS notices
- `docs/SPEC.md` (a new section 5.5 for streams), `crates/ui/src/labels.rs`, `approved_words.txt`

## Depends on

091 (deps rebuild, rebase on it; 092 and 093 come with it). 108, 109, 110 (the live path and the live clock).

## Parallel with

121 (photo RAW) after the deps lines are split. Other areas are independent.

## Acceptance tests

- `srt_url_parses_caller_and_listener`
- `srt_url_reads_latency_stream_id_and_passphrase`
- `rtsp_url_parses_with_udp_and_tcp`
- `rtmp_url_parses_pull_and_listen`
- `bad_stream_url_gives_a_reason`
- `passphrase_is_masked_in_display_and_debug`
- `recent_urls_never_hold_a_passphrase`
- `settings_file_never_holds_a_passphrase`
- `reconnect_waits_1_2_4_then_8_seconds`
- `dropout_raises_no_signal_with_its_time_range`
- `no_signal_uses_the_live_clock`
- `stream_facts_show_in_the_file_tab`
- `fact_strip_shows_stream_bit_rate_and_loss`
- `open_stream_panel_masks_the_passphrase`
- `ffmpeg_build_lists_the_stream_protocols`
- `srt_caller_opens_and_shows_frames_and_audio` (long)
- `srt_listener_opens_and_shows_frames_and_audio` (long)
- `srt_with_passphrase_opens` (long)
- `srt_statistics_read_round_trip_and_loss` (long)
- `rtsp_tcp_opens_and_shows_frames_and_audio` (long)
- `rtsp_udp_opens_and_shows_frames_and_audio` (long)
- `rtmp_pull_opens_and_shows_frames_and_audio` (long)
- `rtmp_listen_opens_and_shows_frames_and_audio` (long)
- `stream_reconnects_after_the_sender_stops` (long)
- `stream_close_frees_everything` (long)

Each long test starts its own loopback sender (FFmpeg, or a small RTSP relay in the test for RTSP) with a generated clip of bounded length.

## Done when

The named tests exist and pass, the fast group passes on macOS and Windows CI, and the report lists what CI proved on each platform and which protocols were only checked on Linux.
