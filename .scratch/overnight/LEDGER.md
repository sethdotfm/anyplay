# Overnight ledger, 2026-12-16

Status is the only truth.

Run notes (cloud, 21:35 PST): GraphQL is refused in this container, so `gh issue view/list` and check.py run through a REST shim on PATH (same JSON fields). The container builds the fast group without libmpv; the long group and native deps are CI only. Clippy cannot run here: winit has no Linux backend enabled, so clippy is CI evidence; fmt and the crate tests run here. Ticket 140 checked: its diff is on review/wave-11 (compact band timeline in shell.rs), no new row. review/wave-11 long (macOS) is red on vp8/vp9 WebM DecodeError, which PR 132 (ticket 142) targets. Owners: #134 implementer-134 (opus), #133 implementer-133 (sonnet); #94 implementer-94 (opus) done; #95 implementer-95 (opus) on overnight/tracks. `merged` here means merged into `review/wave-11`; rc cleanup closes the issue once it is on main.

RC (02:34 PST): PR 109 merged into main as 08fb192 (merge commit, same tree as ad8b971, CI run 50025390035 green). Tag, prerelease and branch deletes are refused for this session type: left to the user, steps at the top of REPORT.md. Cleanup 1 and 2 done.

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #132 | 0 open PRs | merged | claude/ticket-142-tap-start-cb8323 | PR for ticket 142 (tap start). Idle since 20:26 PST, so the orchestrator took it at 22:20: Windows long failed `mkv_with_one_keyframe_plays_every_frame` ("ffmpeg could not make the clip": test read ANYPLAY_FFMPEG, the trimmed build) - fixed in 8db6376, base merged in (bbbd56f). Will squash-merge as one 142 commit when CI is green. `stream_reconnects_after_the_sender_stops` ("timed out waiting for NO SIGNAL") also failed on Windows; predates 132, watching PR 109 Merged 00:20 PST as squash 2d7b185 on review/wave-11 after CI on bbbd56f: macOS long and both package jobs green; Windows long fixed codecs and gen_media but still failed `stream_ends_when_the_sender_stops` ("a stopped sender must end the stream") and `stream_reconnects_after_the_sender_stops` ("timed out waiting for NO SIGNAL"), both also red on review/wave-11. Cause: Child::kill stops only the Chocolatey ffmpeg shim, so the sender runs on and also held the step to its 90 min cancel. Fixed by 91baf63 (taskkill /T in the test sender) on review/wave-11. 91baf63 proven on Windows long CI (job 154172430973): both stream tests pass, job 21 min. Only red there: `header_probe_under_300ms` ("avi_dnxhd.avi took 351.0854ms"), a timing budget that passed on the two runs before; rerun. 01:45 PST: the rerun had `gen_media_reference_values` red on Windows ("opus.ogg track 0 channel 0: peak -19.862938 vs -20", 2 of 4 runs); 4d59830 allows 0.3 dB on the Opus peak only. macOS native deps never got a runner twice (cancelled, no steps). |
| #131 | 0 open PRs | merged | claude/vp9-notchlc-hap-support-5d1f76-5bnmco | PR for ticket 143 (HAP, NotchLC). User said wait for its session; see PLAN stream 0 00:25 PST: the local session pushed d9a19fa (one commit, `143 xtask: test the HAP variants and NotchLC`) at 00:12 PST, so hands off until 01:12 PST. 01:15 PST: taken over (last commit 00:12, over an hour). macOS long already green on d9a19fa. Merged review/wave-11 in (eba3526) for the Windows sender fix; local fmt, clippy and probe+xtask fast tests pass. Will squash-merge as one 143 commit when CI is green. Merged 01:51 PST as squash 2b03b3e. CI on eba3526: macOS long and package green; Windows long had every 143 test green (hap_alpha, hap_q, notchlc, every_sample, gen_media_hap_notchlc_set) but red `mpv_log_removed_after_close` ("the log names the file", fixed by d360641: wait up to 3 s for the line) and Windows fast red `windows_list_does_not_panic_without_devices` ("took 1.902535s"; the 1 s is ticket 025 acceptance, left as is, rerun). |
| #134 | 1 ci | merged | work/134 | ac3a5fe on review/wave-11 (21:30 PST). Cause: forked children (ChildGuard pre_exec) hold the socket fd until exec; tests rebind with a 2 s AddrInUse retry. Linux: 200/200 loops. macOS CI on PR 109 pending. Issue, not ticket 134: this is ticket 145 |
| #133 | 3 settings | merged | work/133 | 12b2b83 on review/wave-11 (21:36 PST). ScrollArea capped by the window, inline links in the help line, SPEC 5.5/5.7 updated, 4 kittest tests. Group-head styling unchanged: user to judge. Issue, not ticket 133: this is ticket 144 |
| #94 | 2 tracks | skipped | overnight/tracks | Ticket 114 built (098c78a after review fixes, draft PR 135 into review/wave-11) but held from the rc: the ticket lists DESIGN.md caption tokens and test `caption_tokens_are_in_both_files`, and tonight's rules forbid DESIGN.md edits, so that test is missing. Question: may ticket 114 add the caption tokens to DESIGN.md? Last attempt: work/94, now overnight/tracks |
| #95 | 2 tracks | skipped | overnight/tracks | Ticket 115 built (7a75548 after review fixes, on overnight/tracks, draft PR 135) but held with #94: it is built on ticket 114's code (Disposition, language table) and cannot land without it. Fast tests pass on Linux; long tests and release_loop compile only on CI. Question: same as #94 (may 114 add its DESIGN.md caption tokens?); if yes, land PR 135 after CI is green. Last attempt: work/95 |
| #41 | done | merged | review/wave-11 | ticket 091 in review/wave-11 |
| #42 | done | merged | review/wave-11 | ticket 092 in review/wave-11 |
| #43 | done | merged | review/wave-11 | ticket 093 in review/wave-11 |
| #44 | done | merged | review/wave-11 | ticket 094 in review/wave-11 |
| #45 | done | merged | review/wave-11 | ticket 095 in review/wave-11 |
| #46 | done | merged | review/wave-11 | ticket 096 in review/wave-11 |
| #47 | done | merged | review/wave-11 | ticket 097 in review/wave-11 |
| #48 | done | merged | review/wave-11 | ticket 098 in review/wave-11 |
| #49 | done | merged | review/wave-11 | ticket 099 in review/wave-11 |
| #50 | done | merged | review/wave-11 | ticket 100 in review/wave-11 |
| #51 | done | merged | review/wave-11 | ticket 101 in review/wave-11 |
| #52 | done | merged | review/wave-11 | ticket 102 in review/wave-11 |
| #53 | done | merged | review/wave-11 | ticket 103 in review/wave-11; PR 76 head is not contained, check nothing of it is missing before closing PR 76 |
| #54 | done | merged | review/wave-11 | ticket 104 in review/wave-11 |
| #55 | done | merged | review/wave-11 | ticket 105 in review/wave-11 |
| #56 | done | merged | review/wave-11 | ticket 106 in review/wave-11 |
| #57 | done | merged | review/wave-11 | ticket 107 in review/wave-11 |
| #58 | done | merged | review/wave-11 | ticket 108 in review/wave-11 |
| #59 | done | merged | review/wave-11 | ticket 109 in review/wave-11 |
| #60 | done | merged | review/wave-11 | ticket 110 in review/wave-11 |
| #61 | done | merged | review/wave-11 | ticket 111 in review/wave-11 |
| #63 | done | merged | review/wave-11 | ticket 112 in review/wave-11 |
| #64 | done | merged | review/wave-11 | ticket 113 in review/wave-11 |
| #89 | done | merged | review/wave-11 | ticket 116 in review/wave-11 |
| #90 | done | merged | review/wave-11 | ticket 117 in review/wave-11 |
| #91 | done | merged | review/wave-11 | ticket 118 in review/wave-11 |
| #92 | done | merged | review/wave-11 | ticket 119 in review/wave-11 |
| #98 | done | merged | review/wave-11 | ticket 122 in review/wave-11 |
| #99 | done | merged | review/wave-11 | ticket 123 in review/wave-11 |
| #101 | done | merged | review/wave-11 | ticket 120 in review/wave-11 |
| #102 | done | merged | review/wave-11 | ticket 121 in review/wave-11 |
| #62 | done | merged | review/wave-11 | spec 23; close after the rc when #94 and #95 are closed or deferred |
| #22 | done | merged | review/wave-11 | spec UX revision 2 in review/wave-11 |
| #23 | done | merged | review/wave-11 | ticket 075 in review/wave-11 |
| #24 | done | merged | review/wave-11 | ticket 076 in review/wave-11 |
| #25 | done | merged | review/wave-11 | ticket 077 in review/wave-11 |
| #26 | done | merged | review/wave-11 | ticket 078 in review/wave-11 |
| #27 | done | merged | review/wave-11 | ticket 079 in review/wave-11 |
| #28 | done | merged | review/wave-11 | ticket 080 in review/wave-11 |
| #29 | done | merged | review/wave-11 | ticket 081 in review/wave-11 |
| #30 | done | merged | review/wave-11 | ticket 082 in review/wave-11 |
| #31 | done | merged | review/wave-11 | ticket 083 in review/wave-11 |
| #32 | done | merged | review/wave-11 | ticket 084 in review/wave-11 |
| #33 | done | merged | review/wave-11 | ticket 085 in review/wave-11 |
| #34 | done | merged | review/wave-11 | ticket 086 in review/wave-11 |
| #35 | done | merged | review/wave-11 | ticket 087 in review/wave-11 |
| #36 | done | merged | review/wave-11 | ticket 088 in review/wave-11 |
| #37 | done | merged | review/wave-11 | ticket 089 in review/wave-11 |
| #39 | done | merged | review/wave-11 | ticket 090 in review/wave-11 |
| #127 | - | deferred | | user 2026-12-16: needs the DeckLink SDK and a release the user publishes. The settings link cleanup is in #133 |
| #128 | - | deferred | | user 2026-12-16: needs the NDI SDK and a release the user publishes. The settings link cleanup is in #133 |
