# Transport

| Button | Key | Action |
| --- | --- | --- |
| START | Home | Go to the first frame |
| -1 FRAME | Left arrow | Go back one frame |
| REVERSE | J | Play backward |
| PAUSE | K | Hold the current frame |
| FORWARD or PLAY | L | Play forward |
| +1 FRAME | Right arrow | Go forward one frame |
| END | End | Go to the last frame |

Space pauses and plays. A click on the picture does the same. While paused, the PAUSE button is STOP: it goes to the first frame, or to IN when the loop is on.

Return goes to the first frame and keeps the play state. The keys 1 to 9 go to 10% to 90% of the file, and 0 goes to the first frame.

All keys are in [Shortcuts](shortcuts.md).

## Shuttle

Each press of L goes one step faster: 1x, 2x, 4x, 8x. J does the same backward. A press of the other key goes one step slower, then stops, then changes direction.

In a file with few keyframes, backward play can start with fewer pictures a second. If the computer decodes the file fast enough, the picture stops for a moment and then plays smoothly, up to 2x.

## Speed

SPEED sets the play speed from 0.25x to 4x.

- Press SPEED to go to the next speed: 0.5x, 0.75x, 1x, 1.25x, 1.5x, 2x, 4x.
- Hold or drag SPEED to set any speed on a dial. The left half of the dial is backward.
- Double-click SPEED to go back to 1x.

The pitch stays correct when the speed changes. There is no sound above 2x or during backward play, and the meters then show no level.

## Timecode and frame number

The readout shows the timecode from the file and the frame number. The first frame is frame 0.

| Mark | Meaning |
| --- | --- |
| TIMECODE NOT SET | The file has no start timecode, so the count starts at 00:00:00:00 |
| DF | The timecode is drop-frame |
| `~` | The number comes from the time and the frame rate. It is exact after ANALYZE FILE |

For a camera or a stream, the readout is TIME SINCE OPEN.
