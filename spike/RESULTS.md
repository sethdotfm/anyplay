# Spike 001 results

Machine: Apple Silicon, macOS 26, mpv 0.42 / libmpv 2.6 (Homebrew), ffmpeg 9.1, Rust 1.100. Windows items are unverified.

## Summary

| Item | Verdict |
|---|---|
| 1. libmpv video in an egui window | works |
| 2. Audio meter tap in mpv's filter chain | works with caveats (the output of `ametadata` must go to UDP, not a file or fifo) |
| 3. UVC camera | fails here (video hangs, no frames); microphone opens |
| 4. Windows | notes only, unverified |

## 1. Video in egui: works

Chosen: hand-written FFI, `src/mpv.rs` (about 160 lines: create, option, command, property string, wait_event, render context). It needs no bindings crate and no pkg-config (the Homebrew mpv.pc fails on a missing libarchive.pc, so `build.rs` links `-L/opt/homebrew/opt/mpv/lib -lmpv` directly). The `libmpv2` crate was not tried.

Design that worked (`src/main.rs`):
- eframe 0.38, glow only (`default-features = false, features = ["glow","default_fonts"]`). In 0.38 `App::ui(&mut self, ui, frame)` replaces `update`. `CreationContext::get_proc_address` supplies the GL loader for `mpv_opengl_init_params`.
- `LC_NUMERIC` set to "C" via `setlocale(4, "C")` before `mpv_create`. Options: `vo=libmpv`, `hwdec=auto-safe`, `ao=null`.
- The update callback only calls `egui::Context::request_repaint`. No client API calls inside it.
- In the egui `PaintCallback`, mpv renders into its own FBO and texture sized to the callback rect (`flip_y=1`), then `glBlitFramebuffer` copies it to the rect on the current framebuffer. This lets the video sit in any panel rect with egui widgets around it. Scissor is disabled around the mpv call. egui_glow restores its own GL state after a callback, and the egui overlay drew correctly on top, so no extra state restore was needed.
- Shutdown in `App::on_exit` (GL context current): `mpv_render_context_set_update_callback(NULL)`, `mpv_render_context_free`, then `mpv_terminate_destroy`.

Evidence:
- `spike play media/test.mov --shot media/shot --quit-after 9`. The screenshots come from egui `ViewportCommand::Screenshot`, which reads the framebuffer including the PaintCallback. `evidence-play-frame.jpg` is a converted copy of the first one. Both frames (read and checked) show testsrc2 upright and in colour with burned-in timecode 00:00:02.933 and 00:00:05.933, matching the egui overlay label `time-pos=2.933333` / `5.933333`. So video is moving, not flipped, and egui composites on top.
- `screencapture -x` also wrote a PNG; it was not inspected.
- Clean exit: log shows `shutdown (render ctx free + terminate_destroy) took 240ms`, then `run_native returned`, process gone. Repeated twice with the same 240 ms. How the 240 ms splits between the two calls was not measured.

Measurements (release, 1280x720 H.264 MOV with AAC, 960x540 point window on a 2x display, steady state while playing):
- Binary: 3.3 MB (`strip`, `lto`, `opt-level=s`, `panic=abort`). Plus Homebrew `libmpv.2.dylib` 4.7 MB, which pulls in the Homebrew ffmpeg and other dylibs (not counted).
- RSS: 180 to 188 MB.
- CPU: about 17% of one core (`top -l 3`). Includes the 100 ms repaint timer for the time label. Whether hwdec was actually in use was not checked.
- Crates: 139 unique crates on macOS in `cargo tree` (eframe/winit/egui dominate). Incremental release build 23 s.

Implementation notes:
- Keep the FBO and blit design. Render only when the update callback fired (this spike renders on every egui paint). Drive idle repaint from the callback plus a timer for the clock.
- On Windows the same code needs a different GL source; see item 4.

## 2. Audio meter tap: works with caveats

Test file: `media/audio16.mov`, 16 mono `pcm_s24le` 48 kHz tracks (`gen_media.sh`), 1 kHz sine, track n at -(n+2) dBFS, track 2 amplitude 1.5 (clips at 0 dBFS), track 7 silent. Also `audio32.mov` (32 tracks).

Working option strings (CLI and libmpv `mpv_set_option_string` take the same text, verified in `spike meter`):

    lavfi-complex = [aid1][aid2]...[aid16]amerge=inputs=16[m];
        [m]astats=metadata=1:reset=1:measure_perchannel=Peak_level+RMS_level+Flat_factor+Peak_count:measure_overall=none,
        ametadata=mode=print:file=udp\\://127.0.0.1\\:9123,
        ebur128=metadata=1:peak=true,
        ametadata=mode=print:file=udp\\://127.0.0.1\\:9124[ao]
    af = lavfi=[pan=stereo|c0=c0|c1=c1]
    runtime monitor switch (mpv_command_string):  af set lavfi=[pan=stereo|c0=c4|c1=c4]

(One line in real use. Each `:` in the URL needs `\\:`: one level for the filtergraph, one for the option. Single quotes did not work.)

Findings:
- Input pads are `[aidN]`, and the final output pad must be `[ao]`. `--af` runs after the complex graph, so the tap in `lavfi-complex` is untouched when `af` changes. Switching `af` at run time worked: `audio-out-params` stayed stereo and the metadata stream continued without a gap.
- Channel layout: amerge warns "No channel layout for input 1" and picks a named 16-channel layout (`fl-fr-fc-lfe-bl-br-flc-frc-sl-sr-tfl-tfr-tbl-tbr-tsl-tsr`). Playback and `pan` with `c0`..`c15` indices work. `aformat=channel_layouts=0xFFFF` fails ("Output channel layout ... not supported"). `channelmap=...:channel_layout=16c` also works. 32 channels works the same (128 astats keys per record).
- Accuracy over 393 records in libmpv: max peak error 0.0021 dB on all channels except 2 and 7 (expected -(n+2) dBFS, e.g. ch1 -3.002, ch16 -18.002). Ch7 Peak_level and RMS_level are `-inf` (all 393 records). Ch2 Peak_level 0.000 (all records), RMS -1.54, `Flat_factor` 22.1, `Peak_count` 556 per frame against 43 for clean channels, so clipping is detectable from Flat_factor/Peak_count, not only from peak = 0.
- Pan check on the CLI: `c0=c0|c1=c1` gives Peak -3.002 and 0.000; `c0=c4|c1=c4` (channel 5 solo) gives -7.002 on both.
- ebur128 `peak=true` adds `lavfi.r128.true_peaks_chN` (linear, ch2 1.005), `true_peak`, plus M, S, I, LRA. It re-blocks to 100 ms frames (4800 samples) and the output frame carries the astats keys of its first 1024-sample frame. So print astats before ebur128 (as above) and treat the astats keys on the ebur128 record as noise. First M/S values are about -120 until the 400 ms window fills.
- Timing fields: each record starts with `frame:N pts:P pts_time:T`. astats frames are 1024 samples (21.33 ms, 46.9 records/s), `pts` in 1/48000 units, `pts_time` in seconds from the start of the stream (not offset by container start time; check for files with a non-zero start).
- Lead over audible output (record `pts_time` minus `time-pos` at arrival, 8 s run): ao=null median 388 ms (max 498); ao=coreaudio median 250 ms (max 343). Minimum 0 is the first record at startup. So values arrive about 0.25 to 0.5 s early. The app must queue records and show the one whose `pts_time` is nearest `time-pos` (plus any measured audio delay).
- Critical caveat: `ametadata file=` is block buffered. With a regular file, a fifo or `/dev/stdout`, nothing arrives for the first seconds and then data comes in bursts about 1 s apart (a regular file stayed at 0 bytes for the first 3 s of a run). That is too late for sync. UDP to 127.0.0.1 delivers continuously, and UDP also does not block mpv if the reader is slow (it drops). Datagrams are slices of one byte stream, so records span packets: reassemble before parsing (`Tap` in `main.rs`). TCP and unix sockets were not tried.
- Fallback (not needed): `ffmpeg -ss 3 -i audio16.mov -filter_complex "[0:a:0]...[0:a:15]amerge=inputs=16[a]" -map "[a]" -f f32le -ar 48000 -` decoded 7 s of 16 channels in 0.10 s CPU, 18 MB RSS. It works but is a second decoder with its own sync and seek handling.

Not tested: seek behaviour of the graph, sync with a video track, real MXF, CPU cost of the tap inside mpv, packet loss under load, a stalled reader.

Implementation: use the lavfi-complex tap with UDP loopback on an OS-assigned port (build the option string after binding), a reader thread that reassembles and parses records into a ring buffer keyed by pts, and `pan` in `af` for monitoring. Run a startup self-check (play a known file, expect the known peaks) before trusting the tap on a new mpv build.

## 3. UVC camera: fails here, packaging notes

- `ffmpeg -f avfoundation -list_devices true -i ""` lists video: `[0] FaceTime HD Camera`, `[1] Capture screen 0`; audio: `[0] Loopback Audio`, `[1] NDI Audio`, `[2] MacBook Pro Microphone`. (The command itself ends with "Input/output error", which is normal for listing.)
- `mpv av://avfoundation:0` without options: mpv logs `Selected framerate (29.970030) is not supported` and lists modes (1920x1080, 1280x720, 640x480 at 15 or 30 fps, and others). The camera needs an explicit rate and size.
- `mpv --demuxer-lavf-o=framerate=30,video_size=1280x720 av://avfoundation:0` logs the supported pixel formats, `Overriding selected pixel format to use uyvy422`, and then hangs with no frames. It ignores SIGTERM; only SIGKILL stops it. `ffmpeg -f avfoundation -framerate 30 -video_size 1280x720 -i 0 -t 2 -f null -` hangs the same way. Most likely this is the macOS camera permission for the launching terminal or app (no prompt was seen and no setting was changed). Not confirmed.
- Audio only, `mpv av://avfoundation::2` (microphone, `pcm_f32le 1ch 48000 Hz`): opens and ends cleanly after `--length=3`. Whether it carried real signal was not checked. `av://avfoundation:0:2` (video plus audio) was not run because video hangs.
- The app must open the camera with a timeout and a visible "waiting for camera permission" state, and must be able to kill the mpv core if open does not return (ADR 0009 destroys the core on close; destroy may also block, so run it off the UI thread). Check `AVCaptureDevice.authorizationStatus` natively before opening.
- `.app` needs in Info.plist: `NSCameraUsageDescription` and `NSMicrophoneUsageDescription`. If code-signed with the hardened runtime: entitlements `com.apple.security.device.camera` and `com.apple.security.device.audio-input` (and `com.apple.security.cs.disable-library-validation` if it loads Homebrew-style dylibs signed by someone else). A binary run from a terminal gets the terminal's permission, so test camera only from the packaged app.

## 4. Windows (unverified, read from headers and `mpv --list-options`)

- `render_gl.h` line 90: "Windows: ANGLE is required (although in theory GL/DX interop could be used)". Without ANGLE, hwdec with the GL render API is limited to the `-copy` variants (`d3d11va-copy`, `dxva2-copy`, `nvdec-copy`); zero-copy needs ANGLE or D3D11. Software decode needs no ANGLE.
- `render_d3d11.h` exists in 0.42: `MPV_RENDER_API_TYPE_D3D11` with `MPV_RENDER_PARAM_D3D11_INIT_PARAMS` and `MPV_RENDER_PARAM_D3D11_FBO` (a D3D11 texture). That is the alternative if the UI moves to a D3D11 or wgpu renderer, but it does not fit the glow backend.
- eframe glow on Windows uses WGL, so mpv's `get_proc_address` must handle `wglGetProcAddress` returning null for GL 1.1 functions (fall back to `GetProcAddress` on opengl32.dll). Not checked.
- Camera: DirectShow. List with `ffmpeg -f dshow -list_devices true -i dummy`. mpv URL: `av://dshow:video=<name>:audio=<name>`, with options such as `--demuxer-lavf-o=video_size=1280x720,framerate=30` or `rtbufsize=`. Device names containing `:` or `=` need escaping. Replace the AVFoundation indices with names.
- Meter tap: UDP loopback is the same on Windows. Named pipes via `file=\\.\pipe\x` are untested and the block-buffering problem would apply. Filter-string escaping is the same, but check how the backslash is passed through the shell.
- `setlocale(LC_NUMERIC, "C")`: LC_NUMERIC is 4 in the MSVC CRT as well; verify for the MinGW build.
- The hwdec list on this mac shows `videotoolbox`, `vulkan`; on Windows expect `d3d11va`, `dxva2`, `nvdec`, `vulkan`.
