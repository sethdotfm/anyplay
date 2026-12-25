# Overnight run 2026-12-24: report

## State

- **All of the run is in the integration branch**, except what waits for you below. #291 merged at 17:18 UTC, 18 minutes after the deadline for the report, because macOS runners were late. All its checks were green: the long group on macOS (308 passed, 0 failed) and Windows (292 passed, 0 failed), and both packages.
- **#313** is the draft into `main`, with the label `long`. Its own checks were green on d68b03c (20:14 UTC, run 51632865061): the fast group on macOS, Windows and Linux, the long group on macOS (308 passed, 0 failed) and Windows (292 passed, 0 failed), and both packages. The macOS jobs waited up to three hours for a runner and I started them again; no test failed. GitHub can still show cancelled jobs from older runs of the same commit. Nothing is in `main`.
- **After the run**, the owner decided #199: COLOR CORRECTION is removed (#315, merged as 94c94fb). On that commit the long group of #313 on macOS had 305 passed and 2 failed (run 51681176219); Windows (291 passed, 0 failed) and both packages were good. `a_late_picture_starts_at_frame_0` was a real fault: in a file whose picture starts late, FRAME and the ruler could be one frame off until ANALYZE. It is corrected in 402 (#316, merged as 6c236d5). `scrub_4k_worst_step_within_budget` was too slow (377 ms, budget 200 ms), as at times before the run; it is not changed. On 6c236d5 (run 51710085124) Windows had 293 passed, 0 failed, and both packages are good. On macOS both tests above passed, and one other failed (306 passed, 1 failed): `window_keeps_drawing_after_first_frame_with_16_channels` saw no picture in 3.5 s. The time to the first picture is the same with and without 402 on Linux under load (24 opens each), so 402 is probably not the cause. A busy runner is likely, not proven. The repeat of that group never started, because the CI cache dropped the macOS libraries. 403 (#328, merged) corrects that.
- **Now:** On 6c93638 (run 51751681003) every check is green but the macOS long group: the fast group on all three, Windows long (293 passed, 0 failed), and both packages. The macOS long group ran three times in full on this app code (one time on 6c236d5, two times on 6c93638). Each run had 306 passed and 1 failed, a different test each time, and each of the three passed in the other two runs:
  - `window_keeps_drawing_after_first_frame_with_16_channels`: no picture in 3.5 s.
  - `still_close_frees_everything`: 5 threads before, 4 after. That is not a leak; the first count probably held a thread that was ending.
  - `backward_play_frame_interval_is_even`: 8.5 pictures/s at 4x, limit 10. In the same run 1x had 19.0 and 2x 20.5. Other runs had 10.0 to 21.5 at 4x.
  Busy CI Macs are the likely cause, not proven. No limit and no test was changed, and I stopped the repeats.
- **The work goes on in `integration/feedback-2026-12-24`**, which holds the code of this run up to 402. #318 is the review guide for both.

## Get the Mac package

```bash
gh run download 51710085124 --repo sethdotfm/anyplay --name AnyPlay-macos-arm64 --dir ~/Downloads/anyplay-overnight
```

The Windows package is `AnyPlay-windows-x64` in the same run. GitHub keeps both for 14 days. I did not open either package: this session cannot download them. They are from #313, the integration branch at 6c236d5: without COLOR CORRECTION and with 402.

## Try first

1. **Move a panel.** Drag a tab to another side, float SCOPES, hide the meters, close and open again. The layout must come back.
2. **Play a file with sound, set IN during play.** INTEGRATED and TRUE PEAK start again at IN with no gap in the sound. These two values are now computed in AnyPlay and not in FFmpeg, so compare one known file with your reference meter.
3. **Put a LUT on, then open a second file, a photo and a stream.** Before, the next file showed CANNOT PLAY THIS FILE.
4. **Open an MKV with captions.** Before, captions stopped after the first one.
5. **Cover the window for a minute during play** (fix 373). Clips in that time must be in the list, and no false PLAYER DROPPED FRAMES.
6. **Press F1.** The documentation opens with no network.

## Decisions for the owner

### First

1. **Loudness values have a new source.** INTEGRATED and TRUE PEAK now come from AnyPlay, from records of 100 ms, and not from FFmpeg (commit 357, #268, ADR 0004 changed). Keep it?
2. **#199, COLOR CORRECTION does nothing.** **Decided: removed** (#315). `DESIGN.md`, `docs/design/mock.html` and `docs/design/ux-revision.md` still name it, for you to change.
3. **#229 and #287, the open parts.** #229: read its comments; the log part is fixed. #287: at the end of a cut file, must PLAY stay stopped or start again?
4. **PR 302 removes two tests.** Both repeat other tests. Agree? `git revert 0c7b49f` brings them back.
5. **mpv has two new patches.** #265: 7.1 sound in a MOV had no sound and no meters. #303: an RTMP stream with sound did not play. Carry them, or send them to mpv?
6. **#311:** in fullscreen, must the picture say NO SIGNAL when a stream stops?
7. **#178, backward play from kept pictures.** It is better on your M1 Pro, and it is too slow to start on machines with no hardware decode, so it is out for now: https://github.com/sethdotfm/anyplay/pull/314. An older package still has it, to try J on your Mac: the same command with run 51590722823. May it start only on a machine that is fast enough?

### Each one with its question

- **#178** (deferred): May the ring start only on a machine that decodes fast enough? See decision 7.
- **#137** (deferred): Can you record a trace on a Windows PC? Reason: needs a trace from a Windows PC
- **#140** (deferred): Do you have a NotchLC sample with alpha that is not client media? Reason: needs a NotchLC alpha sample that is not client media
- **#127** (deferred): When does the DeckLink SDK license check happen? Reason: release needs the SDK and a check of its license terms
- **#128** (deferred): When does the NDI SDK license check happen? Reason: release needs the SDK and a check of its license terms
- **#195** (deferred): P2: rare, cause not proven, no test can fail first. Question: may a decode error at the start of a file show later than now, if the cause is then sure?
- **#199** (done): COLOR CORRECTION is removed, #315.
- **#206** (deferred): P3: only a machine that builds the libraries again after a version change. A change in deps/ also starts a new native build on CI. Question: fix it after this run?
- **#224** (deferred): P1 if true. Question: with two windows open on a Mac, does Cmd+Q close both?
- **#254** (deferred): P2. Question: may the box of a timeline mark show the first marks that fit and one line with the number of the others?
- **#257** (deferred): P2. Question: for a start timecode that cannot exist, show TIMECODE NOT SET, or count from the nearest that exists?
- **#258** (deferred): P3. Question: refuse each IPv6 address without brackets?
- **#259** (deferred): Which of these small faults do you want fixed?
- **#260** (deferred): Which of these small faults do you want fixed?
- **#261** (deferred): Which of these small faults do you want fixed?
- **#262** (deferred): Which of these small faults do you want fixed?
- **#263** (deferred): Suspicions, none proven. Investigate them, or close the issue?
- **#279** (deferred): the proposed fix refuses pipes that open today. Question: refuse a pipe with no writer, or open each pipe off the window thread?
- **#285** (deferred): An 8-channel file: ANALYZE measures the loudness of channels 1 and 2 only. Which channels must it measure?
- **#289** (deferred): OPEN HELP shows nothing when the documentation is missing. Which message do you want?
- **#290** (deferred): Small gaps from the UX test. Which ones do you want?
- **#310** (deferred): P3, new readout. Question: must the fact strip of a stream show the format, or only the tabs as SPEC 5.3 says?

### Seen by the run, not an issue

- **Copyright line.** Check the holder in `LICENSE` and the notices (#184).
- **Source offer for GPL.** `deps/versions.toml` and `SOURCES.txt` point to `meyerproinc/anyplay`. The repository is `sethdotfm/anyplay`.
- **TRUE PEAK limit.** SPEC 6.2 and the code disagree (#180).
- **CI.** A push to a branch with no pull request runs no CI now (PR 194). 50 of 122 failed runs in the history had no macOS runner and no failed test (#187).
- **Package size.** SPEC 7.7 and 7.9 against the sizes of the real build (PR 191).
- **Settings file.** Two windows that save in the same moment can still lose one change. A damaged file is kept as `settings.json.bad`.
- **FFmpeg 9.1.** ANALYZE of a range that ends before a track starts can hit a race in FFmpeg. AnyPlay runs it again, up to 8 times. A patch for FFmpeg exists and is tested, but it is not in the build.
- **ANALYZE and the live meters.** With tracks of different length, the live meters still stop at the end of the shortest track.
- **Not fixed, seen by a fixer:** a paused open of a 25 fps MP4 shows 0.04 s and not 0 in about 1 of 4 opens (10 of 40), also before this run. After a jump of the timestamps, meter events of a stream get a wrong time of day (from reading). A damaged VP8 or VP9 WebM shows no DECODE ERROR.
- **`-Dgpl=false` for libmpv.** Not built. From reading the sources, nothing that AnyPlay uses on macOS and Windows would be lost.

## Rows

| Issue | Stream | State | Pull request or commit |
|---|---|---|---|
| #177 | playback | merged | PR 190 reviewed, merged with PR 291 |
| #178 | playback | deferred | PR 264 merged with PR 291, and commit 399 takes the ring out, PR 314 brings it back: two long tests fail with it on machines with no hardware decode |
| #184 | license | merged | PR 189 merged. The -Dgpl=false build was not done |
| #176 | linux | merged | PR 194 reviewed, merged with PR 291 |
| #179 | ui | merged | PR 191 reviewed, merged with PR 291 |
| #149 | ui | merged | PR 292 is reviewed; its author ran the long group on Linux: 195 passed, 10 failed, each explained, merged with PR 291 |
| #169 | panels | merged | PR 234 reviewed. Follow-ups in #266, merged with PR 291 |
| #180 | site | merged | PR 193 merged. Owner: SPEC 6.2 and the code disagree on the TRUE PEAK limit |
| #181 | site | merged | PR 192 reviewed; the MIT license and page.html are in, merged with PR 291 |
| #182 | plugins | done, pull request open for review | PR 2 of anyplay-decklink is open, CI run green; the SDK build and a real card are not proven |
| #183 | plugins | done, pull request open for review | PR 2 of anyplay-ndi is open, CI run green; the SDK build is not proven |
| #185 | quality | merged | report only; closing summary posted |
| #186 | quality | merged | report complete; its PRs are in PR 291 |
| #187 | quality | merged | PR 301 and PR 302, merged with PR 291 |
| #188 | quality | merged | report posted; gaps are #283 to #290 |

**88 findings fixed:** #196, #197, #200, #201, #204, #205, #198, #202, #203, #207, #209, #218, #217, #208, #210, #219, #211, #212, #213, #214, #215, #216, #222, #230, #231, #232, #228, #223, #229, #225, #226, #227, #233, #235, #265, #246, #242, #251, #255, #252, #266, #238, #239, #240, #241, #243, #244, #245, #247, #248, #249, #250, #253, #256, #268, #269, #270, #276, #280, #281, #275, #271, #272, #273, #274, #278, #277, #283, #284, #286, #287, #293, #294, #295, #296, #297, #298, #299, #300, #303, #304, #305, #306, #307, #308, #309, #311, #312. No issue was closed: close them when you agree.

Fixed only in part: #198 (backward seek of a stream), #205, #207, #214 (the live meters), #229, #287, #299 (no message when a new window cannot start), #300 (the test of the alpha shader), #304 (not tested: does the caution clear when the device returns), #307 (a change of the channel count during a stream), #311 (fullscreen).

## Seam probes

| Probe | Result |
|---|---|
| 1. The default layout renders the same as `main` at the four display scales | Pass: I drew 5 states at 2 window sizes and 1x, 1.25x, 1.5x and 2x, just before and just after the panels went in. All triangles that show are the same. Against `main` itself the picture differs, because #179 and the fixes change the UI on purpose |
| 2. A press on an alarm shows its unit when it is docked elsewhere, floating or hidden | Pass: `a_fact_press_finds_its_unit_wherever_it_is`, and the code was read |
| 3. An older settings file loads with the default layout, and a portable folder keeps one layout for each computer | Pass: `an_older_settings_file_opens_with_the_default_workspace`, `each_computer_keeps_its_own_workspace` |
| 4. Close with floating windows open frees everything | Pass for the parts that run: `release_loop`, `release_loop_handles_flat`, `release_loop_rss_flat` and `release_loop_window` are green on macOS (e6f77bb). On Windows `release_loop`, `release_loop_handles_flat` and `release_loop_rss_flat` are green. The loop does not open a floating window, so that part is not proven |
| 5. The cached sidebar and mark boxes update when their unit moves or changes size | Pass: `a_moved_or_resized_panel_draws_as_new` |
| 6. Each new setting and shortcut has a docs entry, and HELP opens the bundled copy | Pass: the tests in `crates/app/tests/docs.rs` |
| 7. The packages hold the docs and the license texts | Pass by the package jobs, which stop when the docs are missing. This session cannot download the packages, so open one and look |

## Red or flaky checks

- **macOS jobs with no runner.** GitHub cancelled many: `The job was not acquired by Runner of type hosted even after multiple attempts`. No test failed there. I started only those jobs again.
- **`gen_media_reference_values`** on Windows: `captions_sound.mkv track 0 channel 0: peak -19.506219 vs -20`. The AAC encoder moves the level. Fixed: the file now has PCM sound (commit 382).
- **`a_log_line_that_is_not_utf8_does_not_end_the_log`**: a race in the test, seen once here. Fixed (commit 381).
- **`scrub_4k_worst_step_within_budget`**: fails on Linux with the software renderer, and failed at times in CI before this run (#187). Not changed.
- **`an_rtsp_picture_stays_live_when_the_window_draws_late`** on Windows, on b70d1be: `hidden 3.32`. A real fault of a fix of this run: a stream with no sound could fall behind while the window was hidden. Fixed (commit 396).
- **Linux only, also without these changes:** `pointer_position_native`, `live_open_missing_device_fails_fast`, `release_loop_rss_flat` (`RSS floor grew 36.9 MB from cycle 10 to 50`). #187 found that glibc keeps the memory: with `MALLOC_ARENA_MAX=1` the test passes.
- **Fullscreen on the Mac:** enter 735 ms and leave 580 ms, over the 50 ms budget. Older than this run.
- **Budgets that CI does not check:** the figures of `cargo xtask bench`. Run it on your Mac.
- **The picture ring of #178 is out.** With it, two long tests failed with their old limits on machines with no hardware decode: `long GOP UHD backward: no picture in 2 s` (macOS two times, Windows one time) and `1x backward: 4.5 pictures/s` and `7.0 pictures/s` (macOS, limit 10). Commit 399 takes the ring out. On the Mac of the owner (M1 Pro) the ring was better than the seeks: 25 pictures/s after about 2 s.
- **The macOS long group on 30c1ed1:** 304 passed and 6 failed, then 305 passed and 5 failed. Two are from the ring. `the_meters_go_on_when_the_sender_starts_its_timestamps_again` and `the_color_follows_a_format_change_in_the_stream` failed both times: the sender in the test fell behind, corrected in 398. `a_seek_to_the_time_of_a_picture_in_an_mkv_shows_it_again` failed one time: a fixed wait in the test, corrected in 397. `scrub_4k_worst_step_within_budget` failed one time (`worst step 356.2 ms, budget 200 ms`). `a_late_picture_starts_at_frame_0` failed one time (`late.ts: 3.061`, limit 0.03 from 3.0): it passed on e6f77bb. It failed again on 94c94fb with the same value: a real fault, corrected in 402 (#316).
- **Correction.** The message of commit 397 says that a macOS runner was at half its usual speed. That is wrong. Since #187 the backward tests count each new picture once, and before they counted each picture two times.
- **`recent_keeps_the_files_of_windows_that_open_together`** (fix 395): failed one time in 23 runs on Linux in the session of #187, with one file lost from RECENT. **Open.** A save goes on without the lock after 500 ms, so a slow disk can be the cause. That is not proven.

## Pull requests and the order to merge

All of the run is in one pull request into `main`: https://github.com/sethdotfm/anyplay/pull/313 (draft). Merge only that one, after your review.

Already in the integration branch, in this order: https://github.com/sethdotfm/anyplay/pull/189 (#184), https://github.com/sethdotfm/anyplay/pull/220 (#202), https://github.com/sethdotfm/anyplay/pull/193 (#180), https://github.com/sethdotfm/anyplay/pull/237 (#228), then https://github.com/sethdotfm/anyplay/pull/291, which holds https://github.com/sethdotfm/anyplay/pull/190 (#177), https://github.com/sethdotfm/anyplay/pull/194 (#176), https://github.com/sethdotfm/anyplay/pull/191 (#179), https://github.com/sethdotfm/anyplay/pull/234 (#169), https://github.com/sethdotfm/anyplay/pull/192 (#181), https://github.com/sethdotfm/anyplay/pull/221 (#203), https://github.com/sethdotfm/anyplay/pull/236 (#209), https://github.com/sethdotfm/anyplay/pull/267 (21 bugs of #186), https://github.com/sethdotfm/anyplay/pull/282 (#277 and a part of #229), https://github.com/sethdotfm/anyplay/pull/292 (#149), https://github.com/sethdotfm/anyplay/pull/301 and https://github.com/sethdotfm/anyplay/pull/302 (#187), https://github.com/sethdotfm/anyplay/pull/264 (#178, taken out again by commit 399) and the commits of batch 3 of #186 and the fix commits 300 to 399. Its text lists each commit with its issue.

Plugins, open for your review, not merged: https://github.com/sethdotfm/anyplay-decklink/pull/2 (#182) and https://github.com/sethdotfm/anyplay-ndi/pull/2 (#183). They do not depend on the order.

## Not proven

- Real cards (DeckLink, AJA), a real NDI network, HDR monitors, and sound by ear.
- The plugin helpers against the vendor SDKs: their CI uses a fake card and a fake runtime.
- The fixes were made and reviewed by an LLM. Read the diff before the merge into `main`.
