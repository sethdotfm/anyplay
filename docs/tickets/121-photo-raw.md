# 121 Open camera RAW photos

## Goal

A camera RAW photo (CR2, CR3, NEF, ARW, RAF, ORF, RW2, DNG, PEF, SRW and the other LibRaw formats) and a phone photo (HEIC, HEIF, AVIF) open like a still of ticket 092: one picture with a default develop, no time line, and the camera facts in the FILE and METADATA tabs.

## Design

- Libraries, each with a reason and a package-size check in the commit message:
  - LibRaw (LGPL-2.1 or CDDL-1.0; AnyPlay uses it under LGPL-2.1) for the RAW formats. Pinned by tarball and SHA-256 in `versions.toml`, built as a shared library with no OpenMP, linked dynamically. Its license goes in the package notices.
  - libheif (LGPL-3.0) for HEIC, HEIF and AVIF. FFmpeg's own HEIF path gives a phone photo as tiles that mpv shows one at a time, so libheif decodes the whole picture. Shared library. Its HEVC and AV1 decoders come through its FFmpeg plugin (the `hevc` and `libdav1d` decoders that the build has already, 091), so there is no second dav1d. No libde265, no encoders.
- New package `anyplay-photo`: the photo kind from the extension and the first bytes, the develop, the facts, and a small EXIF reader for the HEIF EXIF block. Without LibRaw or libheif at build time the package builds and says the format is not available, as `anyplay-player` does without libmpv.
- Default develop (no creative look): the white balance as shot, the camera matrix to sRGB primaries (the same as Rec.709), the sRGB transfer curve, no automatic brightness, highlights clipped, 16 bit for each channel. HEIF and AVIF use their own color tags.
- Open: a photo skips the ffprobe header probe and reads its header with LibRaw or libheif. The develop decodes the picture once, off the UI thread, and gives mpv a 16-bit PPM picture through a stream callback (no temporary file; `demuxer-lavf-format=ppm_pipe`), shown with 092's still rules: one frame, PLAY, scrub and speed off, STILL in the time slot. Zoom (101) works. The develop is the one decode that showing the picture needs, so it is not a job; nothing else reads the whole file.
- Facts: the FILE tab shows a PHOTO group: MAKE, MODEL, LENS, ISO, SHUTTER ("1/250 s"), APERTURE ("f/2.8"), FOCAL LENGTH ("50 mm"), CAPTURE TIME, RAW SIZE ("6000×4000") and BIT DEPTH ("14 bit"). A missing value shows NOT IN HEADER. The METADATA tab shows the same values as a tree under PHOTO. The fact strip: CODEC shows the format (for example "CANON CR2"), FRAME SIZE the developed size, COLOR "SRGB FULL SDR", DURATION STILL.
- A RAW that LibRaw cannot read shows CANNOT PLAY THIS FILE with the format name.
- Test media: generate a DNG (uncompressed CFA with EXIF tags, written by xtask) and HEIC and AVIF (with the tools that gen-media's FFmpeg and libheif provide). LibRaw and FFmpeg cannot write the other RAW formats, and no tiny sample with a license that allows a commit is known, so CR2, CR3, NEF, ARW, RAF, ORF, RW2, PEF and SRW are listed as untested in the report. If `xtask/media/samples.toml` (PR 96) has merged, extend it; if not, add a `photos` set to gen-media.

Source: operator request of 2026-12-16 (wave 11, area S11). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/photo/` (new package `anyplay-photo`)
- `crates/player/src/photo.rs` (show a developed picture through a stream callback)
- `crates/app/src/photo.rs` (open a photo, facts into the view model), the photo hook in `crates/app/src/session.rs`, the photo extensions in `crates/app/src/open_dialog.rs`
- The PHOTO group in `crates/ui/src/panels/file_tab.rs` and `metadata_tab.rs`
- `deps/versions.toml` (the `[libraw]` and `[libheif]` tables), their steps in `deps/build-*.sh`, the license notices in `xtask/src/package*.rs`
- `xtask/media/photos.toml` or `samples.toml`, `xtask/src/gen_media*`
- `docs/SPEC.md` sections 2, 4.1 and 7.8 (FILE), `crates/ui/src/labels.rs`, `approved_words.txt`

## Depends on

091 (dav1d), 092 (still rules). Rebase on 093 (the last deps change of S1).

## Parallel with

120 after the deps lines are split. Other areas are independent.

## Acceptance tests

- `photo_kind_reads_extension_and_magic`
- `raw_extensions_cover_the_libraw_formats`
- `exif_reader_reads_make_model_and_exposure`
- `exif_reader_reads_big_and_little_endian`
- `exif_reader_refuses_a_truncated_block`
- `shutter_aperture_and_focal_length_format`
- `photo_facts_show_in_the_file_tab`
- `missing_photo_fact_shows_not_in_header`
- `photo_metadata_shows_in_the_metadata_tab`
- `open_dialog_lists_photo_extensions`
- `photo_without_libraw_says_not_available`
- `dng_develops_with_as_shot_white_balance` (long)
- `dng_facts_read_make_model_iso_and_bit_depth` (long)
- `heic_opens_and_draws_a_frame` (long)
- `avif_opens_and_draws_a_frame` (long)
- `dng_opens_as_a_still_and_draws_a_frame` (long)
- `photo_close_frees_everything` (long)

## Done when

The named tests exist and pass, the fast group passes on macOS and Windows CI, and the report lists the RAW formats that have no sample.
