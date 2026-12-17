# anyplay-ndi

The NDI helper program of ADR 0013 (`docs/adr/0013-decklink-helper-program.md`, NDI section).
It is its own executable. AnyPlay does not link it. It speaks the NDI messages of
`crates/ndi/src/protocol.rs`, protocol 1.0, on stdin and stdout.

The NDI SDK is not in this repository and is never needed by the main build. Build the helper on
a machine that has the SDK:

```
NDI_SDK_DIR=/path/to/NDI_SDK cargo xtask ndi-helper
```

Without `NDI_SDK_DIR` the command does nothing and succeeds. With it, the asset and its
`.sha256` file go to `target/ndi`.

The helper loads the NDI runtime when it starts (`NDIlib_v6_load` from the runtime library, as
`Processing.NDI.DynamicLoad.h` describes), so a computer without the runtime still gets a
`hello` with `runtime: false`, and the settings row links to NDI Tools.

NDI® is a registered trademark of Vizrt NDI AB. https://ndi.video

## State of this source

| Part | State |
| --- | --- |
| `hello` with the runtime check, `bye`, `list_sources`, `open_source`, `format`, `timecode`, `close` | Written. Not yet built against a real SDK. |
| Pictures and audio into the shared memory | Not written. `opened` names no shared memory (size 0). |
| NDI HX in the `format` message | The standard SDK gives decoded frames and does not say which codec the sender used, so the helper reports `full`. Telling HX apart needs the NDI Advanced SDK or a later check. |

The frame path needs a real source to test, so it comes with the manual check on a network
(see the PR for ticket 123).
