# anyplay-decklink

The DeckLink helper program of ADR 0013 (`docs/adr/0013-decklink-helper-program.md`).
It is its own executable. AnyPlay does not link it. It speaks protocol 1.0 on stdin and stdout.

The Blackmagic DeckLink SDK is not in this repository and is never needed by the main build.
Build the helper on a machine that has the SDK:

```
DECKLINK_SDK_DIR=/path/to/Blackmagic_DeckLink_SDK cargo xtask decklink-helper
```

Without `DECKLINK_SDK_DIR` the command does nothing and succeeds. With it, the asset and its
`.sha256` file go to `target/decklink`.

## State of this source

| Part | State |
| --- | --- |
| `hello`, `bye`, `list_devices` (cards, modes, key and fill, channels) | Written. Not yet built against a real SDK. |
| `open_input`, `open_output`, `start`, `stop`, shared memory, `timecode`, `status` | Not written. The helper answers `error` with code `internal`. |

The control side is small on purpose. The frame path needs a real card to test, so it comes
with the manual check on hardware (see the PR for ticket 113).
