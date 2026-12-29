# Verify a file from start to end

This task checks one recorded file before you deliver it or after you receive it. Have the delivery specification with you: AnyPlay shows the values, and you compare them. AnyPlay gives no pass or fail and makes no report, so write down what you find.

## 1. Open the file

1. If the specification has a loudness value, press SETTINGS and select the [LOUDNESS TARGET](settings.md#loudness-target).
2. Drop the file on the window, or press OPEN, then OPEN FILE. The file opens stopped on its first frame.

If the picture area shows CANNOT PLAY THIS FILE, stop here and see [Troubleshooting](troubleshooting.md#cannot-play-this-file).

## 2. Compare the facts

1. Read the [strip under the top bar](facts.md): codec, frame size, frame rate, scan, color, audio, duration and bit rate.
2. Press a fact to open the tab that has more. An amber value is not in the file, or AnyPlay selected it.
3. In the FILE tab, look at START TIMECODE and REEL NAME.
4. In the AUDIO tab, look at the number of tracks, their layout and their language.

## 3. Look at the alarms

The list at the left of the picture shows NO ALARM, or an entry for each caution and warning. Press an entry to go to its time or to its tab. [Alarms](alarms.md) tells what each one means.

COLOR ASSUMED is frequent. It means that a color tag is not set, not that the picture is wrong. See [Color](color.md).

## 4. Look at the picture

1. For a log picture, select its LUT in [SETTINGS](settings.md#lut). The line under the name must be APPLIED.
2. Press Home and look at the first frame. Press End and look at the last frame. The left and right arrows go one frame at a time.
3. Go back to the start and press Space. Look at the full file.
4. Press E for [false color](picture.md#false-color-and-peaking) to see levels that are too dark or too bright, and P for peaking to check the focus. Press the key again to turn it off.
5. Press G to see if titles stay in the [safe frames](picture.md#safe-frames).

When you see a fault, press Space to stop. Write down the timecode under the picture.

![The AnyPlay window with a file after a clip. The alarm list at the left shows CLIP and TRUE PEAK in red and COLOR ASSUMED in amber, and the timeline has a red mark at the time of the clip.](images/window.webp)

## 5. Listen

1. While the file plays, look at the [meters](meters.md). Each channel that must have sound must move.
2. Press SOLO on one channel at a time to hear that the channels are in the correct order.
3. Press T to hear the next audio track, and do the same again.

## 6. Check the captions

If the file has captions, press C to show them and Shift+C for the next track. The [CAPTIONS tab](captions.md) lists the text and its times.

## 7. Analyze the full file

Some values are not in the header. In the FILE tab, press ANALYZE, then ANALYZE FILE. It reads the full file, so it can take a long time.

| Look at | In the tab |
| --- | --- |
| FRAMES MISSING IN FILE | VIDEO |
| The frame rate type: CFR or VFR | VIDEO |
| The bit rate graph and the exact frame count | FILE |
| The integrated loudness, the loudness range and the true peak | AUDIO |

INTEGRATED under the meters is only for the part that you played. Use the value in the AUDIO tab for the full file. ANALYZE reads the active audio track, so do it again for each track that you must measure. See [Analyze](analyze.md).

## 8. Close

Look at the alarm list one more time, because ANALYZE can add entries. Then press CLOSE. AnyPlay does not use the file any more, and you can move it or eject its drive.

PLAYER DROPPED FRAMES is not a fault of the file. It means that this computer was too slow. See [Playback is not smooth](troubleshooting.md#playback-is-not-smooth).
