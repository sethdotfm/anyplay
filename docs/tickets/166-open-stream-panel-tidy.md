# 166 Tidy the OPEN STREAM panel and list the URLs it takes

## Goal

The operator sees which URLs OPEN STREAM takes before typing one, and the panel's rows line up.

## Design

- Every row has its name at the left and its control in one column: the URL field, the protocol segments and the SRT fields start at one x and end at one x. Before this, the URL field started right after its name and the other controls sat in a 320 px column, so no two edges met.
- Text in the fields sits on the field's vertical center, as in the FIND field. Before, it sat at the top.
- While the URL names no protocol, the panel lists the forms it takes under the URL field: `srt://host:port` (CALLER), `srt://:port` (LISTENER), `rtsp://user:password@host/path`, `rtmp://host/app/key`, `rtmps://host/app/key`.
- SPEC 15 listed network streams as out of scope while 5.8 specified them. 15 now names only what streams do not cover (HLS, DASH, other sign-in).
- `docs/VERIFICATION.md` gets a network streams table for a real sender, because CI only sends over loopback.

Source: operator request of 2026-12-21. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/stream_panel.rs`, `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `docs/SPEC.md` (5.8, 15), `docs/VERIFICATION.md`
- Tests: `crates/ui/tests/stream_panel.rs`

## Acceptance tests

- `open_stream_panel_lists_the_url_forms_until_a_protocol_is_typed`
- `open_stream_panel_fields_share_one_column`
- `open_stream_panel_text_sits_mid_field`
