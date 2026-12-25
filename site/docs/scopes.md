# Scopes

The SCOPES tab shows scopes of the picture that you see, with the LUT if one is in use.

| Scope | Shows |
| --- | --- |
| WAVEFORM | The luma of each picture column. IRE is at the left and 8-bit code values are at the right |
| PARADE | Red, green and blue side by side |
| VECTOR | Cb against Cr, with boxes for the color bars at 75% and 100% and a line for skin tone |
| HISTOGRAM | How many pixels have each value, for luma, red, green and blue |

Press a name to turn that scope on or off. One is always on. COLOR draws the traces in color, and MONO draws them in gray. A red or yellow trace is a picture color, not a warning.

Point at the top of a scope to show its grip, then drag the grip to give that scope its own place, beside the picture or in its own window. To put it back, drag it onto the SCOPES tab, press its name there, or close its window.

![The waveform in a place of its own under the picture, with the IRE scale at the left. The SCOPES tab at the right has the buttons of the four scopes.](images/panel-scope.webp)

OVERLAY, or the S key, shows the same scopes over the picture. Drag the overlay by its top edge.

The levels use the color matrix and the range in use, with an [override](color.md#put-a-value-over-a-tag) when you set one.

The scopes read a copy of the picture reduced to 480 x 270 or less. A very small detail can be missing from the trace.
