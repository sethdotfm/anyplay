# Overnight report, 2026-12-16 to 17

DISCLOSURE: This was written by an LLM. Review it before you rely on it.

## Blocked: the tag, the prerelease and the branch deletions are yours

v0.2.0-rc.1 is merged into `main` with a merge commit (08fb192, PR #109, 02:34 PST). This cloud session may not push tags ("RPC failed; HTTP 403"), create releases ("Creating, editing, or deleting releases is not permitted for this session type") or delete branches (HTTP 403 on push --delete and on the REST refs API). It also cannot download CI artifacts: the artifact host productionresultssa2.blob.core.windows.net is outside this session's network. So these steps are left for you, from your Mac:

```bash
git fetch origin && git tag -a v0.2.0-rc.1 08fb192ac361514ff9533ef0b5788f2a8399a48b -m "AnyPlay v0.2.0-rc.1" && git push origin v0.2.0-rc.1
```

```bash
gh run download 50025390035 -R sethdotfm/anyplay -n AnyPlay-macos-arm64 -D rc/mac && gh run download 50025390035 -R sethdotfm/anyplay -n AnyPlay-windows-x64 -D rc/win
```

```bash
gh release create v0.2.0-rc.1 -R sethdotfm/anyplay --prerelease --verify-tag --title "AnyPlay v0.2.0-rc.1" --notes-file .scratch/overnight/RELEASE_NOTES.md rc/mac/* rc/win/*
```

The notes are in `.scratch/overnight/RELEASE_NOTES.md` on this branch (disclosure first, tickets by number and title, what is not included). The artifacts expire 14 days after 2026-12-17.

Cleanup step 3 (50 remote branches whose tip is on `main`):

```bash
git push origin --delete claude/094-routes-in-monitor claude/095-meter-ballistics claude/096-meter-height claude/charming-newton-ml7uxz claude/charming-newton-ml7uxz-092 claude/charming-newton-ml7uxz-093 claude/cool-franklin-twvud4-105 claude/cool-franklin-twvud4-106 claude/cool-franklin-twvud4-107 claude/cool-franklin-twvud4-111 claude/ecstatic-dirac-zet0af claude/ecstatic-dirac-zet0af-121 claude/exciting-ptolemy-szeani claude/exciting-ptolemy-szeani-123 claude/s7-docs-packaging claude/s7-share-dialog-helpers claude/ticket-112-graphs-49b5eb claude/ticket-124-play-rules-995498 claude/ticket-125-speed-dial-7799f5 claude/ticket-126-minimap-pinch-fbc0f2 claude/ticket-127-scrub-100c27 claude/ticket-128-live-fps-7ae841 claude/ticket-129-volume-reset-7c6785 claude/ticket-130-surround-c51596 claude/ticket-131-drops-0d0839 claude/ticket-132-transitions-181a70 claude/ticket-135-number-keys-d658ca claude/ticket-136-typed-in-out-6a9864 claude/ticket-137-rule-separator-a790bd claude/ticket-138-belay-023-a6e1d5 claude/ticket-139-clear-clip-405636 claude/zealous-fermat-dw4q37 claude/zealous-fermat-dw4q37-117 claude/zealous-fermat-dw4q37-118 claude/zealous-fermat-dw4q37-119 claude/zen-curie-hsp5iz integration/wave-11 ticket/070-on-integration ticket/097-seven-transport-buttons ticket/098-speed-dial ticket/099-timeline-readability ticket/100-scrub ticket/101-picture-zoom-pause ticket/102-alpha-badge-and-switch ticket/104-luts ticket/108-live-modes-audio ticket/109-live-clock ticket/110-live-color ticket/112-analyze-graphs wave11/sample-generator 
```

Kept: `main`, `review/wave-11` (base of draft PR #135), `overnight/tracks` (PR #135), `work/*`, `integration/ready-1`, this run branch, and branches with commits not on `main`: the squash-merged PR #131 and #132 branches, `claude/140-fullscreen-band`, `claude/ticket-133-fullscreen-420f0f`, `claude/ticket-134-audio-polish-03164b`, `claude/vp9-notchlc-hap-support-5d1f76`, `ticket/103-minimal-fullscreen` (PR #76's last commit; `main` has the same change).

## Streams

| Row | Result | Commit on main | Branch / PR |
| --- | --- | --- | --- |
| #134 ticket 145, pipe socket test | merged | ac3a5fe | work/134 |
| #133 ticket 144, settings tidy | merged | 12b2b83 | work/133 |
| PR #132 ticket 142, tap start | merged (squash) | 2d7b185 | claude/ticket-142-tap-start-cb8323 |
| PR #131 ticket 143, HAP and NotchLC | merged (squash) | 2b03b3e | claude/vp9-notchlc-hap-support-5d1f76-5bnmco |
| #94 ticket 114, captions | skipped | none | overnight/tracks, draft https://github.com/sethdotfm/anyplay/pull/135 |
| #95 ticket 115, audio tracks | skipped | none | same PR #135 |

Merge order on review/wave-11: ac3a5fe (145), 12b2b83 (144), 2d7b185 (142), 91baf63 (Windows stream test fix), 4d59830 (Opus peak), 2b03b3e (143), d360641 (mpv log test), ad8b971 (version). Then PR #109 into main as 08fb192.

## Decisions for you

1. **#94 and #95 (PR #135):** may ticket 114 add its caption tokens to DESIGN.md? Ticket 114 names those tokens and the test `caption_tokens_are_in_both_files`, and tonight's rules forbid DESIGN.md edits. If yes, add the tokens and the test, then land PR #135 once CI is green. 115 is built on 114's code, so it waits with it. PR #135 has not run the long group.
2. **#133 group-head styling** was left as it was. Look at the settings panel and decide.
3. **`windows_list_does_not_panic_without_devices` / `list_does_not_panic_without_devices`:** the 1 s limit comes from tickets 024/025, and CI saw 1.9 s ("took 1.902535s" on Windows fast; 1.87 s on a Mac before). It passed on the final run. Keep 1 s, or time a warm second call?
4. **`header_probe_under_300ms`** saw "avi_dnxhd.avi took 351.0854ms" once on Windows long and passed on the final run. It is a SPEC budget, so I left it alone.
5. #127 and #128 (DeckLink and NDI helper releases) stay deferred and open: they need the vendor SDKs.

## CI and evidence

- Final run, pull_request ci run 50025390035 on ad8b971 (same tree as 08fb192): fast, native deps, long and package all green on macOS arm64 and Windows x64, and `verify Windows x64` green. That is the only Windows evidence. Nobody ran this build on Windows by hand.
- Not green on the same commit: the push copy of `ci` (fast macOS cancelled) and `deps` (build macOS arm64 cancelled). Both jobs never got a macOS runner (0 steps). The `deps` macOS build was rerun at 02:33 PST; its result is not checked here. `main` has no branch protection.
- Fixed tonight on Windows long:
  - `stream_ends_when_the_sender_stops` ("a stopped sender must end the stream") and `stream_reconnects_after_the_sender_stops` ("timed out waiting for NO SIGNAL"). Cause: on CI, `ANYPLAY_REF_FFMPEG` is a Chocolatey shim, and `Child::kill` stopped only the shim, so the real ffmpeg kept sending. The orphan also held the Long tests step until its 90 min cancel. Fix 91baf63 (taskkill /T in the test sender). Windows long now takes about 21 min.
  - `gen_media_reference_values` ("opus.ogg track 0 channel 0: peak -19.862938 vs -20", 2 of 4 runs): 4d59830 allows 0.3 dB on the Opus peak only.
  - `mpv_log_removed_after_close` ("the log names the file"): d360641 waits up to 3 s for the line.
  - vp8/vp9 WebM DecodeError on macOS and Windows long: fixed by ticket 142.
  - `mkv_with_one_keyframe_plays_every_frame` ("ffmpeg could not make the clip"): 142's test now uses the full reference ffmpeg (8db6376).
- #134: the 200 local loops of the pipe tests ran on Linux. macOS evidence is CI: `pipe_stop_ends_thread_and_frees_socket` passed on macOS fast on every run after the merge (12b2b83, 91baf63, eba3526, ad8b971).
- In this container, workspace clippy and `workspace_builds` fail because winit has no Linux backend. Clippy ran per crate here; CI ran the full lint.
- GraphQL is refused in this container, so `gh issue view/list` and check.py ran through a REST shim with the same JSON fields.

## Seam probes

1. Settings panel scrolls to its last row with the CAPTIONS group: not applicable to the rc, because CAPTIONS comes with 114 (held). `settings_panel_scrolls_to_last_row` is green without it. Run it again on PR #135.
2. Audio track change with the meters tap running: not applicable to the rc (115 is held). PR #135 has the fix that a failed tap restart still sets `aid`, but this was not tested on CI.
3. `pipe_stop_ends_thread_and_frees_socket` green on macOS CI after every merge: yes (see above).

## Closed on GitHub (each comment starts with the disclosure line)

- PRs merged: #132, #131, #109.
- PRs closed as "Shipped in v0.2.0-rc.1.": #65 #66 #67 #68 #69 #70 #71 #72 #73 #74 #75 #76 #77 #78 #79 #80 #81 #82 #83 #84 #85 #86 #87 #88 #93 #96 #97 #100 #103 #104 #105 #106 #107 #108. For #76, `main` has the same change as its last commit, and the comment says so.
- Issues closed: #22 #23 #24 #25 #26 #27 #28 #29 #30 #31 #32 #33 #34 #35 #36 #37 #39 #41 #42 #43 #44 #45 #46 #47 #48 #49 #50 #51 #52 #53 #54 #55 #56 #57 #58 #59 #60 #61 #63 #64 #89 #90 #91 #92 #98 #99 #101 #102 #133 #134.
- Left open: #62 (spec 23; 114 and 115 are not done), #94, #95, #127, #128.
- Branches deleted: none (blocked, see the top).

## Clean-up that is yours

- Step 4 of the plan (local sessions and worktrees).
- The 126 minimap session has uncommitted work in worktree `ticket-126-minimap-pinch-fbc0f2`.
- The "Media player UI and codec improvements" session has 3 uncommitted files in `media-player-ui-codecs-b7ddde`. Its PR #93 is shipped and now closed.
- Archive the failed "Wave 11 overnight" session.
- The local sessions for PR #131 and #132 can be closed: both PRs are merged.
