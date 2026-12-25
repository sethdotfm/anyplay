# Color

The COLOR tab shows each color tag two times. FILE VALUE is what the file says. VALUE IN USE is what the picture has now.

| Row | Meaning |
| --- | --- |
| PRIMARIES | The color primaries, such as BT.709 |
| TRANSFER | The transfer curve |
| MATRIX | How the file stores RGB as luma and chroma |
| RANGE | Limited or full |

If a tag is not set, the file value is NOT SET, the player selects a value, and that value has the word ASSUMED. The alarm list then shows COLOR ASSUMED. This does not mean that the picture is wrong. It means that the file does not say how to show it, so a different player can select a different value.

AnyPlay does not change the color tags of the file.

## Tags that disagree

A file can state its color tags in two places: in the container (such as MOV or MP4) and in the bitstream of the codec. If the two are different, the file value is CONFLICT, with the CONTAINER value and the BITSTREAM value under it. The fact strip shows CONFLICT, and the alarm list shows COLOR TAG CONFLICT. VALUE IN USE shows which of the two the picture has. A different player can use the other one.

AnyPlay reads this from the first picture of MP4, MOV, MKV and MXF files. It does not check the rest of the file.

## Put a value over a tag

If a tag is wrong or not set, you can look at the picture with a different value:

1. Open the COLOR tab.
2. Press the button of PRIMARIES, TRANSFER, MATRIX or RANGE.
3. Select a value. The picture changes at once, also when it is stopped.

| Tag | Values |
| --- | --- |
| PRIMARIES | AUTO, BT.709, BT.2020, DISPLAY P3, DCI-P3 |
| TRANSFER | AUTO, BT.709, PQ, HLG |
| MATRIX | AUTO, BT.709, BT.601, BT.2020 NC, YCGCO |
| RANGE | AUTO, LIMITED, FULL |

The value has the word OVERRIDE, and FILE VALUE does not change. The fact strip shows OVERRIDE with an X, and the alarm list shows COLOR OVERRIDE. Press the X to set all four tags to AUTO. AUTO is the value of the file, or the value that the player selects when the tag is not set.

An override is only for the open source. The next file opens at AUTO, and AnyPlay does not save it or write it to the file. The LUT, the [scopes](scopes.md), false color and peaking use the picture with the override.

| Source | Tags that you can change |
| --- | --- |
| Video file, JPEG | All four |
| PNG and other RGB pictures | PRIMARIES and TRANSFER. RGB has no matrix and no limited range |
| Camera, NDI and network stream | The same as for a file. A stream that connects again keeps the values |
| Photo (camera RAW, HEIC, AVIF) | None |

## HDR

AnyPlay shows HDR files (PQ or HLG) converted to SDR. The fact strip then has the tag TONE-MAPPED, and the COLOR tab shows TONE-MAPPED TO SDR. AnyPlay does not send HDR to an HDR display. Do not judge the HDR look of a picture here.

The COLOR tab also shows MASTERING DISPLAY, MAXCLL and MAXFALL when the file has them.

## Display profile

AnyPlay does not use the color profile of your display. Do not judge exact colors on a wide-gamut display.

## LUT

A LUT changes the picture that you see. It does not change the meters, the facts or the file.

- In [SETTINGS](settings.md#lut), press LOAD to open a `.cube` file, or press one of the LOG TO 709 buttons.
- CLEAR removes the LUT.
- Under the name, and in the COLOR tab, APPLIED shows that the picture has the LUT. NOT AVAILABLE. NO PICTURE shows for media with sound only. FAULT gives the reason when the LUT did not run, and the picture is then plain.
- The [scopes](scopes.md) show the picture with the LUT.

The built-in S-LOG3, LOGC3, V-LOG and C-LOG3 are curves only. They do not convert the color gamut.

AnyPlay does not save which LUT is in use, so a new window always opens with no LUT.
