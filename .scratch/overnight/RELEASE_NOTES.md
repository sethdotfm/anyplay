DISCLOSURE: This was written by an LLM.

AnyPlay v0.2.0-rc.1 is a release candidate for wave 11. It is an internal MeyerPro build for operators to check before v0.2.0. Review it before you rely on it.

## Packages

From CI run 50025390035 on ad8b971, which has the same tree as the release merge commit 08fb192:

- macOS (Apple Silicon): the `.app` in a zip.
- Windows x64: the portable folder in a zip, and the MSI installer.

## Tickets in this release

- 021 Player: transport commands
- 049 Resource release test
- 056 Play DNxHD and DNxHR
- 057 Show the video of AVI files
- 058 Write a crash log on Windows and macOS
- 059 Stop the ProRes crash on Windows
- 060 Keep the drop overlay working on Windows
- 061 Move the alarms to a sidebar
- 062 Show "no audio" on the meters, not as an alarm
- 063 Give the playhead more information
- 064 Alpha background setting and key/fill split view
- 065 Make the speed readout a control
- 066 Route each channel with an L, R, M or X tag
- 067 Keep long menus and long button labels inside the window
- 068 Cut live input latency
- 069 Show the version number
- 070 Move the settings into the top bar
- 071 Give the details tabs more room
- 072 Use the AnyPlay icon for the window
- 073 Tidy the Windows portable folder
- 074 Add a Windows installer
- 075 Add the fit rule for labels and menus
- 076 Fix the speed readout and menu
- 077 Draw the tabs as a strip
- 078 Move the settings to one panel
- 079 Rename MEASURE to ANALYZE and move it to the top bar
- 080 Add the fact strip
- 081 Show caution values in the warn color
- 082 Record faults as events with ranges
- 083 Show the alarm sidebar as a ranked record
- 084 Revise the timeline
- 085 Caption the transport and the readout
- 086 Add IN and OUT points and the loop
- 087 Analyze the range
- 088 Revise the meters and the loudness cells
- 089 Clean live mode and the empty state
- 090 Adopt the Belay Lab UI tokens
- 091 Build in every FFmpeg-native codec, container and parser
- 092 Open still images
- 093 Allow the lut3d filter in the FFmpeg build
- 094 Route any channel to L, R, M or X in MONITOR
- 095 Add a meter ballistics setting
- 096 Resize the meters by dragging
- 097 Show seven transport buttons
- 098 Rework the speed control with a drag dial
- 099 Make the timeline readable
- 100 Make scrubbing fast and quiet
- 101 Click the picture to pause, scroll to zoom
- 102 Badge the alpha and switch KEY, FILL, SPLIT
- 103 Add a minimal fullscreen mode
- 104 Load LUTs and built-in color transforms
- 105 Fix the top bar, the text and Escape
- 106 Add the window model and the shortcuts panel
- 107 Show all metadata and find it by fuzzy match
- 108 Fix the live modes and the live audio
- 109 Use one clock for every live time
- 110 Fix the live color
- 111 Add the light theme
- 112 Make the analyze graphs bigger and add audio over time
- 113 Add DeckLink input and output as an installable plugin
- 116 Add the scopes in a drawer tab
- 117 Add loudness targets
- 118 Show the picture geometry and find the active picture
- 119 Test the layout at four display scales
- 120 Open SRT, RTSP and RTMP streams
- 121 Open camera RAW photos
- 122 Capture from AJA cards
- 123 Receive NDI sources
- 124 Fix the play rules and the transport buttons
- 125 Center the speed dial on zero
- 126 Move the minimap off the picture and zoom by pinch
- 127 Make the scrub and the backward play smooth
- 128 Show the live frame rate
- 129 Add a master volume fader and reset the monitor patching
- 130 Show where the picture ends
- 131 Tell a frame missing from the file from a frame the player dropped
- 132 Animate the theme change and the menus, fast
- 133 Smooth the fullscreen view and give it a button
- 134 Touch up the audio section
- 135 Number keys jump through the file
- 136 Type a timecode for IN or OUT
- 137 Use a vertical rule as the separator
- 138 Follow Belay Lab UI v0.2.3 colors and shadows
- 139 Clear a channel's clip by clicking it
- 140 Put the fullscreen controls in the band and add the timeline
- 141 Zoom the analyze graphs and smooth their lines
- 142 Start the meters tap without losing video frames
- 143 Test the HAP variants and NotchLC
- 144 Tidy the settings panel, inline the plugin links, and scroll
- 145 Make the meters pipe socket test reliable on macOS

Test fixes in the same release: the Windows stream tests now stop the whole sender process tree; the Opus reference peak allows 0.3 dB; the mpv log test waits for the log line.

## Not included

- 114 Captions and 115 Audio tracks. Both are built on draft PR #135 and wait for one decision: may ticket 114 add the caption tokens to DESIGN.md?
- The DeckLink and NDI helper releases (issues #127 and #128). They need the vendor SDKs. The plugins are in the code, but no helper package is published.
- Windows is checked by CI only. Nobody has run this build on a Windows machine by hand.
