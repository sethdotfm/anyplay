# Manual verification

Until a named person runs the Windows tables below on a Windows PC and signs them, the Windows GUI is unverified. CI builds and tests the Windows logic, the player without a window and the release loop, but CI runners have no GPU, no camera and no audio device (SPEC section 14).

This file covers what no automated test covers: the packaged Mac app, network streams from a real sender, everything on a real Windows PC, and the STE review of the label words. Write the result of each step in its row: PASS, FAIL with a short note, or NOT RUN with the reason.

Use files that are like the files you verify at work. For the timing steps, use a large file (10 GB or more) on the SMB share that you use every day.

## macOS, packaged app

Build with `cargo xtask package`, or take `AnyPlay-macos-arm64` from the CI run. Copy the zip to the Mac under test through the file share, so the quarantine flag is set as it will be for an operator.

| Step | Do this | Expected result | Result |
| --- | --- | --- | --- |
| 1 | Unzip the file. | `AnyPlay.app` is in the folder. | |
| 2 | Run `xattr -dr com.apple.quarantine AnyPlay.app` in Terminal. | No output. (Without this step, Gatekeeper blocks the ad-hoc signed app.) | |
| 3 | Open `AnyPlay.app` from Finder. | The window opens maximized with the menu bar in view, not in fullscreen, and shows the Empty state. No dialog. | |
| 4 | Press OPEN CAMERA for the first time. | The macOS camera prompt shows the text from `Info.plist`. The live bar shows "ALLOW CAMERA ACCESS IN THE SYSTEM PROMPT" while the prompt is open. | |
| 5 | Wait 10 s, then press Allow. | The camera picture shows. The wait did not cause an error. | |
| 6 | Select a paired audio input. | The microphone prompt shows the text from `Info.plist`. After Allow, the meters move with sound. | |
| 7 | Press CLOSE, then OPEN CAMERA again. | No prompt. The picture shows in less than 3 s. | |
| 8 | Drag a file over the window and drop it on PLAY IN THIS WINDOW. | The file opens in this window. | |
| 9 | Drop a file on OPEN NEW WINDOW. | A second window opens with the file. The first window does not change. | |
| 10 | In the second window, press OPEN CAMERA. | No prompt. The camera picture shows. | |
| 11 | Open the large file on the SMB share. Measure the time from the drop to the first frame with a stopwatch. | Less than 2 s (SPEC section 11). Write the time. | |
| 12 | Press CLOSE, then eject the share in Finder. | The share ejects. No "in use" message. | |
| 13 | Close all windows. In Activity Monitor, search for `anyplay`, `ffprobe` and `ffmpeg`. | No process is found. | |
| 14 | To check the denied path: in System Settings, Privacy and Security, Camera, turn AnyPlay off. Press OPEN CAMERA. | The live bar shows NO CAMERA PERMISSION and the help line. | |
| 15 | Quit AnyPlay. In Finder, right-click a `.mov` file and select Open With. | AnyPlay is in the list. The default app at the top of the list did not change. | |
| 16 | Select AnyPlay. | AnyPlay starts and the file opens in its window. No "cannot open files" dialog. | |
| 17 | With that window still open, use Open With, AnyPlay on an `.mxf` file. | A second window opens with the `.mxf` file. The first window still shows the `.mov` file. | |
| 18 | Close the second window. In the first window press CLOSE, then use Open With, AnyPlay on a `.dng` file. | The photo opens in the first window. No new window. | |
| 19 | Quit AnyPlay. Beside `AnyPlay.app`, make a folder named `AnyPlay Data` with a folder `LUTs` in it, and copy two `.cube` files into `LUTs`. Start AnyPlay and open SETTINGS. | `AnyPlay Data/settings.json` appears when you change a setting. LOAD lists the two files; a press on one changes the picture. | |
| 19a | On an exFAT USB drive, put `AnyPlay.app` and the unzipped Windows folder at the top. Start the Mac app, open SETTINGS, press ?, then MAKE PORTABLE. Set THEME to LIGHT and select an audio output. Quit, and start `AnyPlay.exe` from the drive on a PC. | ? shows the help. `AnyPlay Data` appears at the top of the drive and the row shows ON. The PC opens in LIGHT with SYSTEM DEVICE. After a choice on the PC, the Mac still has its own audio output. | |
| 20 | Open a file, quit, then start AnyPlay and open the OPEN menu. | The file is in the list under OPEN STREAM. | |
| 21 | Turn the network off. Press F1, then type `loop` in the find field. | The browser opens the documentation from the app, and the find field lists results. | |

Tested by: ______________________  Date: __________  macOS version: __________  Mac model: __________

## Network streams

Run on the Mac with the packaged app. You need a second computer, or the same Mac, with `ffmpeg` to send. Use the commands in `crates/player/tests/stream_support/mod.rs` as the sender (they send the same test picture and tone that CI uses). CI opens every protocol on one machine over loopback; these steps cover a real network and a real sender.

| Step | Do this | Expected result | Result |
| --- | --- | --- | --- |
| 1 | OPEN, then OPEN STREAM. | The panel lists the URL forms for SRT, RTSP, RTMP and RTMPS under the URL field. | |
| 2 | Send SRT as a listener on the sender. Type `srt://<sender IP>:9000` and press OPEN STREAM. | Picture and meters within 3 s. The FILE tab shows PROTOCOL SRT, ROUND TRIP and PACKET LOSS. | |
| 3 | Repeat step 2 with a passphrase on both sides. Type it in PASSPHRASE. | The stream opens. The settings file and `~/Library/Logs` do not hold the passphrase. The RECENT list shows the URL with no passphrase. | |
| 4 | Repeat step 3 with a wrong passphrase. | NO SIGNAL and NEXT TRY IN n s in the live bar. No picture. | |
| 5 | Type `srt://:9000`, press OPEN STREAM, then start a caller on the sender. | WAITING FOR SENDER until the sender starts, then the picture. | |
| 6 | Open an RTSP camera or server with a user and password in the URL. | The stream opens. The RECENT list shows the URL with no password. | |
| 7 | Pull from an RTMP server, then from an RTMPS server. | Both open. | |
| 8 | During a stream, stop the sender for 10 s, then start it again. | A NO SIGNAL event opens in the sidebar, and it closes when the picture comes back. | |
| 9 | Press CLOSE during NEXT TRY IN. | The tries stop and the Empty state shows. The sender's log shows no new connection attempt. | |

Tested by: ______________________  Date: __________  Sender: __________

## Windows

Take `AnyPlay-windows-x64` from the CI run. Copy the zip to the PC through the file share.

| Step | Do this | Expected result | Result |
| --- | --- | --- | --- |
| 1 | Unzip the file. | The AnyPlay folder holds only `AnyPlay.exe`, `runtime`, `licenses` and `docs`. `runtime` holds `libmpv-2.dll`, the FFmpeg DLLs, `ffprobe.exe` and `ffmpeg.exe`. | |
| 2 | Start `AnyPlay.exe`. If SmartScreen shows "Windows protected your PC", select More info, then Run anyway. | The window opens maximized with the taskbar in view, not in fullscreen, and shows the Empty state. No console window. Restore Down gives a smaller window. | |
| 3 | Open `h264_709.mp4` from the test media set with OPEN. | The picture shows in the window, not black and not in a separate window. | |
| 4 | Press each transport key: Space, J, K, L, Left arrow, Right arrow, Home, End. | Each key does the action in SPEC section 4.3. The timecode follows. | |
| 5 | Open `multichannel_16.mov` and press PLAY with speakers or headphones on. | You hear the tone. The meters move with the sound, with no visible delay. | |
| 6 | Drop a file on PLAY IN THIS WINDOW, then another on OPEN NEW WINDOW. | Each opens where you dropped it. | |
| 7 | Connect a UVC camera. Press OPEN CAMERA, select it, and select a paired audio input. | The picture and the meters show. If Windows camera privacy is off, the bar shows NO CAMERA PERMISSION. | |
| 8 | Unplug the camera while it plays. | The bar shows CAMERA DISCONNECTED. The window does not stop responding. | |
| 9 | Open a file, press CLOSE, then delete the file in Explorer. | The file deletes. No "in use" message. | |
| 10 | Open a file, press ANALYZE in the FILE tab, then ANALYZE FILE, and press CLOSE while the jobs run. In Task Manager, Details, look for `ffprobe.exe` and `ffmpeg.exe`. | Neither is in the list. | |
| 11 | Open the large file on the SMB share. Measure the time to the first frame with a stopwatch. | Less than 2 s (SPEC section 11). Write the time. | |
| 12 | Close AnyPlay. Rename `runtime` to `runtime-old` and start `AnyPlay.exe`. Then rename it back. | A box names `runtime\libmpv-2.dll` and AnyPlay stops. No Windows loader error. | |
| 13 | Start `AnyPlay.exe`, open a file, press CLOSE and close the window. Open `%LOCALAPPDATA%\AnyPlay\crash`. | No `mpv-<pid>-<n>.log` file is left from this run (SPEC, "Crash log"). The folder is empty or holds only the files of earlier crashes. | |
| 14 | Turn the network off. Press F1, then type `loop` in the find field. | The browser opens the documentation from the `docs` folder, and the find field lists results. | |

Tested by: ______________________  Date: __________  Windows version: __________  GPU: __________

## Windows installer

Take the `.msi` from the same `AnyPlay-windows-x64` artifact. Use a standard user account for steps 1 to 7. The MSI is not signed, so Windows can warn before it starts: SmartScreen shows "Windows protected your PC" (select More info, then Run anyway), or the file shows "Unknown publisher".

| Step | Do this | Expected result | Result |
| --- | --- | --- | --- |
| 1 | Double-click the MSI. Accept the license and select Install. | No admin prompt. AnyPlay is in `%LOCALAPPDATA%\Programs\AnyPlay` with the same files as the zip. | |
| 2 | Open the Start menu and type AnyPlay. | The AnyPlay entry has the cyan icon and starts the Empty state. There is no desktop shortcut. | |
| 3 | Open Settings > Apps > Installed apps. | One AnyPlay entry with the version from the last line of SETTINGS. | |
| 4 | Start AnyPlay from the Start menu and open `h264_709.mp4`. | The picture shows. Same as step 3 of the Windows table, from the installed copy. | |
| 5 | Install an MSI with a higher version from a later CI run. | Still one AnyPlay entry, with the new version. | |
| 6 | Start the MSI again and select Remove. | The remove page names `%APPDATA%\AnyPlay` (settings) and `%LOCALAPPDATA%\AnyPlay\crash` (crash logs) as the folders that stay. | |
| 7 | Uninstall AnyPlay from Settings > Apps. | The install folder and the Start menu entry are gone. The settings file and the crash logs stay. | |
| 8 | As an admin, start the MSI, select Advanced, then "Install for all users of this machine", and tick "Desktop shortcut" on the features page. | A UAC prompt shows. AnyPlay is in `C:\Program Files\AnyPlay`, with a desktop shortcut. Uninstall removes both. | |
| 9 | Install the MSI again for the current user (step 1). In Explorer, right-click a `.mov` file and select Open with. | AnyPlay is in the list. The default app of `.mov` did not change. | |
| 10 | Select AnyPlay. Then, with that window open, use Open with, AnyPlay on an `.mxf` file. | The `.mov` file opens in a new AnyPlay window. The `.mxf` file opens in a second window. | |
| 11 | Uninstall AnyPlay. Right-click the `.mov` file and select Open with. | AnyPlay is not in the list. | |
| 12 | Unzip the zip build and start `AnyPlay.exe` once. Right-click the `.mov` file and select Open with. | AnyPlay is not in the list: Open With needs the MSI. | |

Tested by: ______________________  Date: __________  Windows version: __________

## STE review of the label words

One person checks each word in `crates/ui/approved_words.txt` against the ASD-STE100 dictionary. For a word that is not in the dictionary, write whether it is a technical name or technical verb that the operator needs, or give the approved word to use. The file has about 460 words.

| Word | In the STE dictionary (yes / no) | If no: technical name, or the word to use | Reviewer note |
| --- | --- | --- | --- |
| | | | |

Reviewed by: ______________________  Date: __________  Dictionary issue: __________
