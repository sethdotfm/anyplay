# Cameras and audio inputs are listed with native APIs

Status: accepted, pending spike 001

## Context

libmpv opens a camera but does not list devices. FFmpeg can print a device list, but only as log text, and its `avfoundation` index changes when a device is plugged in. The pairing control needs stable names for cameras and audio inputs, and the mode list needs resolutions and frame rates.

## Decision

The `capture` crate lists devices with the platform API: AVFoundation on macOS and the DirectShow device enumerator on Windows, so that the names match what FFmpeg's input devices accept. AnyPlay opens a device by name where the platform allows it. The spike confirms name against index on macOS.

## Consequences

- `capture` has two platform modules and a pure URL builder that the fast group tests.
- Device names with a colon or other reserved characters need escaping or a fallback to index. The URL builder owns that rule.
- Listing devices on macOS can trigger the permission prompt. AnyPlay lists devices only when the operator presses OPEN CAMERA or opens a selector in the live input bar.
