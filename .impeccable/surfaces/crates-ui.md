---
version: 1
slug: "crates-ui"
primary_target: "crates/ui"
related_targets: []
---

# Main window

Mode: Operate. Audience: broadcast and post operators verifying a recorded file or a live camera. Task: accept or reject the media in under a minute. Constraints: dark cockpit, STE100 labels, big controls, no embellishment, light and lazy.

## Direction contract

THESIS: The window is a quiet instrument panel that reports faults, not a player that shows off. It refuses the media-player default of a full-bleed video with floating translucent controls and a hidden info drawer.

OWN-WORLD: Neutral chroma-free greys so the UI never biases colour judgement. One hyperlegible family (Atkinson Hyperlegible Next for labels, Mono for every number). Colour is a state vocabulary only: cyan for operator selection, amber for caution, red for warning. Flat panels, 1px dividers, no shadows, no gradients.

STORY: The operator drops a file, sees picture and meters at once, reads the fault strip, plays a few seconds, solos a channel, reads bitrate and colour values, then closes or keeps the file.

FIRST VIEWPORT: Top bar 56px: OPEN, file name, fault strip at right. Left: video at 16:9, then a 40px timeline, then a 64px transport row with timecode. Right column 480px: meters (all channels, LUFS readouts), then tabbed readouts FILE, VIDEO, AUDIO, COLOR, METADATA.

FORM: pinned direction. seed: none (pinned). "Use dark cockpit and STE100 principles for clarity." "Controls should be big and tactile and ergonomic so the operator has direct control over what they need." "This is for pros who need information and reliability, not flashy UI."

SIGNATURE: The fault strip. Dark with "NO FAULTS" when normal; each abnormal finding is a labelled amber or red annunciator. Pressing one opens the panel or time where the fault is.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
