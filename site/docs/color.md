# Color

The COLOR tab shows each color tag two times: the FILE VALUE and the PLAYER VALUE.

| Row | Meaning |
| --- | --- |
| PRIMARIES | The color primaries, such as BT.709 |
| TRANSFER | The transfer curve |
| MATRIX | How the file stores RGB as luma and chroma |
| RANGE | Limited or full |

If a tag is not set, the file value is NOT SET, the player selects a value, and that value has the word ASSUMED. The alarm list then shows COLOR ASSUMED. This does not mean that the picture is wrong. It means that the file does not say how to show it, so a different player can select a different value.

AnyPlay does not change the color tags of the file.

## HDR

AnyPlay shows HDR files (PQ or HLG) converted to SDR. The fact strip then has the tag TONE-MAPPED, and the COLOR tab shows TONE-MAPPED TO SDR. AnyPlay does not send HDR to an HDR display. Do not judge the HDR look of a picture here.

The COLOR tab also shows MASTERING DISPLAY, MAXCLL and MAXFALL when the file has them.

## Display profile

AnyPlay does not use the color profile of your display unless you set [COLOR CORRECTION](settings.md#color-correction) to ON.

## LUT

A LUT changes the picture that you see. It does not change the meters, the facts or the file.

- In [SETTINGS](settings.md#lut), press LOAD to open a `.cube` file, or press one of the LOG TO 709 buttons.
- CLEAR removes the LUT.
- Under the name, and in the COLOR tab, APPLIED shows that the picture has the LUT. NOT AVAILABLE. NO PICTURE shows for media with sound only. FAULT gives the reason when the LUT did not run, and the picture is then plain.
- The [scopes](scopes.md) show the picture with the LUT.

The built-in S-LOG3, LOGC3, V-LOG and C-LOG3 are curves only. They do not convert the color gamut.

AnyPlay does not save which LUT is in use, so a new window always opens with no LUT.
