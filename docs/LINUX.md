# AnyPlay on Linux

Linux x64 is experimental (SPEC section 2). It exists so that agents and developers can build AnyPlay, test it and use its UI in a container with no screen. There is no package, no camera input and no hardware decode, and no DeckLink, NDI or AJA support. The commands are for Ubuntu 24.04.

## Build

```bash
sudo apt-get install -y --no-install-recommends meson ninja-build cmake pkg-config nasm patchelf patch make g++ git curl python3 xz-utils libpulse-dev libasound2-dev libfontconfig-dev zlib1g-dev libgtk-3-dev libegl1 libgl1-mesa-dri libxkbcommon-x11-0
```

```bash
cargo xtask deps
```

```bash
cargo build --release -p anyplay
```

`cargo xtask deps` runs `deps/build-linux.sh`. It builds the pinned FFmpeg and libmpv into `target/deps/linux-x64` in about 6 minutes on 4 cores, and a second run continues where the first one stopped. The libmpv of Ubuntu 24.04 is too old for the options that AnyPlay sets. Without the deps the app still builds, and it cannot play.

The fast group is the same as on the other platforms: `cargo test --workspace`.

## Run with no screen

These add a virtual screen, a window manager, a silent sound device, and tools for the mouse, the keyboard and screenshots.

```bash
sudo apt-get install -y --no-install-recommends xvfb xauth openbox xdotool imagemagick pulseaudio pulseaudio-utils dbus-x11 ffmpeg
```

Make a clip:

```bash
ffmpeg -y -f lavfi -i testsrc2=size=1280x720:rate=25 -f lavfi -i sine=frequency=1000:sample_rate=48000 -t 30 -c:v libx264 -pix_fmt yuv420p -c:a aac -ac 2 -timecode 01:00:00:00 /tmp/clip.mp4
```

Check playback and exit (0 means that the playhead moved and stopped):

```bash
LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s "-screen 0 1600x1000x24" ./target/release/anyplay --check-play /tmp/clip.mp4
```

Start a session that stays open:

```bash
export DISPLAY=:77 LIBGL_ALWAYS_SOFTWARE=1 XDG_RUNTIME_DIR="$(mktemp -d)"
Xvfb :77 -screen 0 1600x1000x24 & sleep 1
openbox &
pulseaudio --daemonize=no --exit-idle-time=-1 -n -L module-native-protocol-unix -L "module-null-sink sink_name=silent" & sleep 1
./target/release/anyplay /tmp/clip.mp4 &
```

Press a key, click, and take a screenshot:

```bash
xdotool key space
```

```bash
xdotool mousemove 130 81 click 1
```

```bash
import -window root /tmp/shot.png
```

- The window opens at 1440x900, so a 1600x1000 screen holds all of it.
- Ctrl+O opens the file dialog. Type a full path, then press Return.
- Use the release build to judge playback. With software OpenGL the debug build drops frames.
- The window system is X11. A Wayland desktop needs XWayland.
