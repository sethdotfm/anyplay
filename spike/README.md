# AnyPlay spike 001

Throwaway code that proves libmpv inside egui and the mpv audio meter tap. Results are in RESULTS.md.

Build and run (macOS, Homebrew mpv; set `MPV_LIB_DIR` if libmpv is elsewhere):

    export PATH="/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH"
    ./gen_media.sh                      # writes media/ (gitignored)
    cargo build --release
    ./target/release/spike play media/test.mov --shot media/shot --quit-after 9   # writes shot1.ppm, shot2.ppm
    ./target/release/spike meter media/audio16.mov [--ao coreaudio] [--chans 32 with media/audio32.mov]
