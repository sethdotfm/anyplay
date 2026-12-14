# 051 macOS app bundle

## Goal

`cargo xtask package` on macOS builds `AnyPlay.app` with the libraries and tools inside, the plist, and an ad-hoc signature.

## Owns

- `xtask/src/package_macos.rs`
- `packaging/macos/Info.plist`, `packaging/macos/AnyPlay.icns`

## Depends on

003, 029, 049

## Parallel with

052.

## Acceptance tests

- `bundle_layout`: The bundle has `Contents/MacOS/anyplay`, the dylibs in `Contents/Frameworks`, `ffprobe` and `ffmpeg` in `Contents/Helpers`, the fonts' `OFL.txt` and the license texts in `Contents/Resources`.
- `bundle_plist_keys`: `Info.plist` has `NSCameraUsageDescription`, `NSMicrophoneUsageDescription`, the bundle id `com.meyerpro.anyplay`, `LSMinimumSystemVersion` 13.0 and `NSHighResolutionCapable`.
- `bundle_no_outside_links`: `otool -L` on every Mach-O in the bundle shows only `@rpath`, `@executable_path` and system paths. Nothing from Homebrew.
- `bundle_signature_valid`: `codesign --verify --deep --strict` passes on the ad-hoc signed bundle.
- `bundle_runs_from_other_path`: The bundle copied to a temporary directory runs `anyplay --version` and a no-window open of a test file.
- `bundle_size`: The bundle is under 80 MB, and the test prints the size against the 60 MB target.
- `bundle_zip`: The output is `AnyPlay-<version>-macos-arm64.zip`, made with `ditto` so that the signature survives.

## Notes

- Sign inside out: dylibs, helpers, then the bundle.
- GPL: include the license texts and a `SOURCES.txt` that says where the source and the build scripts are.
