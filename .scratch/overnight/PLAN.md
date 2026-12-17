# Overnight plan, 2026-12-16 into 2026-12-17

Process: `~/.claude/skills/overnight/RUN.md`. Implementers: `~/.claude/skills/overnight/IMPLEMENTER.md`. Where this plan differs from RUN.md, this plan wins.

Goal from the user: finish the outstanding wave 11 work, merge it into `main` as **v0.2.0-rc.1**, and clean up the repo. The user reviews the rc in the morning and gives new notes then.

## Cloud run (read first)

This run is a cloud session, chosen by the user. It cannot see the user's Mac: no local sessions, worktrees, main checkout or `/Users/seth` paths. So, for this run:
- Run files live in `.scratch/overnight/` on the branch `claude/anyplay-agents-status-fcf9ef`. Work from the repo root on that branch for the run files only. After every ledger change, commit `.scratch/overnight/` (force add, it may be ignored) and push that branch, so the user can follow along. Never merge that branch anywhere.
- Code work happens on `review/wave-11` and stream branches, in their own worktrees or clones in the container. Merges into `review/wave-11` happen in one dedicated worktree, one at a time.
- Ignore every local path below (`/Users/seth/...`, the d68056 worktree, the main checkout, `PATH=/opt/homebrew/...`). Use the container's cargo.
- If the container cannot build the native deps or the fast group (libmpv, FFmpeg), say so once in the ledger and rely on CI for each push. CI is the evidence either way.
- You cannot list or message local sessions. Two local sessions may still push to PR 131 and PR 132. Do not push to those PR branches while their last commit is under an hour old; after that you may fix them yourself.
- Skip cleanup step 4 (sessions and worktrees): the user does it in the morning. List it in the report as theirs.
- If `PushNotification` is not available or not delivered, write the message at the top of REPORT.md and push it.

## Scope label and the check

This repo has no `ready-for-agent` label. Tonight's label is `wave-11`. Always run the check as:

```
python3 -I ~/.claude/skills/overnight/check.py --label wave-11
python3 -I ~/.claude/skills/overnight/check.py --label wave-11 --stop
```

Ledger rows `#131` and `#132` are pull requests, not issues: read them with `gh pr view`, and skip them in phase 0's `gh issue view` cache. Issue #133 is ticket 144 and issue #134 is ticket 145; tickets 132 to 134 are other, shipped work. Rows `#22` to `#39` are the UX revision 2 issues, already built, tracked so cleanup closes them.

## Base and checkouts

- Base branch: `review/wave-11` (draft PR 109 into `main`). Stream branches come off it and merge back into it. Phase 2's `integration/overnight` is not used: `review/wave-11` is the integration branch.
- Main checkout: `/Users/seth/Desktop/anyplay`. Phase 0: `git switch review/wave-11` there (the branch was freed from the test worktree tonight). Merges run there, one at a time.
- `/Users/seth/Desktop/anyplay/.claude/worktrees/anyplay-test-media-generation-d68056` is detached and holds a 35 GB `target` with the full native deps built. Reuse it for package builds (`git switch --detach origin/review/wave-11` first). Do not delete it.

## Guardrails (from AGENTS.md and the user's rules)

- Cargo is not on PATH in Bash. Prefix commands with `PATH="/opt/homebrew/opt/rustup/bin:$PATH"`.
- Before a push, run only: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (fast group) and the tests you added or changed, by name. CI runs the long group. Never run `cargo xtask test-long` locally.
- One ticket is one commit, subject `NNN <crate>: <summary>`, body lists the acceptance tests. Docs-only: `docs: <summary>`.
- A ticket edits only the files it names. Labels live in `crates/ui/src/labels.rs` and pass `labels_use_approved_words`. Colours and sizes come from `theme.rs`. Do not edit `DESIGN.md`, `PRODUCT.md`, `docs/design/mock.html` or theme tokens.
- Anything written on GitHub as the user starts with `DISCLOSURE: This was written by an LLM.`
- PR bodies end with the Claude Code line from the session's attribution rule.
- CI is the only Windows evidence. Each PR states what CI proved on Windows.
- `main` and tags: untouched until the rc step below, which the user approved tonight. No other push to `main`. Never force push `main` or `review/wave-11`.
- Do not publish the DeckLink or NDI helper releases (`decklink-v*`, `ndi-v*`).

## Phase 0 extras

- Ticket 140 (fullscreen controls in the band): its PR 129 was closed but its subject is in the `review/wave-11` log. Check its diff landed; if part is missing, add a row and list it in the report.
- If `gh pr merge 109` fails on branch protection or a required review, do not work around it: push the user and finish the rest.

## Tracking agents

Several local sessions exist (see Cloud run: you cannot see them). Treat a PR branch with a commit in the last hour as owned. For your own subagents, log in the ledger notes which one owns which row, and never start a second one on the same row.

- `t142-tap-start` (local_60c39dd3-9056-4b3a-b6dd-fbdd98ac94fc), worktree `ticket-142-tap-start-cb8323`, owns PR 132. It was working at 21:00 PST.
- "VP9, NotchLC, and HAP support" (local_4fb6366e-c664-4f98-b5d6-c2bcdc46da52), worktree `vp9-notchlc-hap-support-5d1f76`, owns PR 131 (ticket 143). The user asked to let it finish.
- "126 Move the minimap off the picture" (local_ffa1e437-c71d-4216-8bf2-fe0902b593a8) still has uncommitted work in `ticket-126-minimap-pinch-fbc0f2`. Its PR 112 is merged. Its edits are uncommitted on the Mac, so leave them; list them in the report for the user.
- "Media player UI and codec improvements" (local_070c1658-f540-4bea-a289-d6e70f9a5a5d) has 3 uncommitted files in `media-player-ui-codecs-b7ddde` and owns PR 93 (already contained in `review/wave-11`). Leave them; list in the report.
- "Wave 11 overnight" (local_343f518e-525a-418b-9342-301cb43af369) is in the failed state. Archive it in cleanup.

## Streams

| stream | rows | files | order |
|---|---|---|---|
| 0 open PRs | #132, #131 | owned by their sessions | merge each into `review/wave-11` when CI is green |
| 1 ci | #134 | `crates/meters/src/pipe.rs` | first, it unblocks green CI for everything else |
| 2 tracks | #94 then #95 | probe, player, ui AUDIO and VIDEO tabs, fact strip, meters routing | 114 then 115 |
| 3 settings | #133 | `crates/ui/src/panels/settings_panel.rs`, `labels.rs` | any time |

Streams 2 and 3 both touch `labels.rs`, and 114 adds a CAPTIONS group to the settings panel. Merge #133 before #94 if it is ready; the #94 implementer merges the stream tip before reporting.

### Per-issue notes

- **#132 (PR, ticket 142).** Its macOS native deps job failed on `curl: (35) Recv failure: Connection reset by peer` (network) and its macOS fast job on the flaky test #134 fixes. If its session is idle and the run has finished, `gh run rerun <run> --failed`. If the only red is the pipe test, merge after #134 lands and the rerun is green. If its session has been idle more than an hour with red CI for another reason, fix it yourself on that branch (see Cloud run), then merge when green.
- **#131 (PR, ticket 143).** Same as #132, but do not touch its branch before 01:00 PST, the user asked to let its session finish.
- **#134.** Brief in the issue body. Opus. Done needs 200 local loops plus green macOS CI.
- **#94 (ticket 114, captions).** Ticket file on `review/wave-11` under `docs/tickets/114-*`. Opus. Large: if it cannot be green by 04:30 PST, leave it on its stream branch with a draft PR into `review/wave-11`, mark it `skipped` with the state and the question, and cut the rc without it.
- **#95 (ticket 115, audio tracks).** Ticket file `docs/tickets/115-*`. Opus. Same 04:30 cutoff. Needs #94 merged into the stream.
- **#133.** Brief in the issue body. Sonnet is enough. The user's words: the install links "are HUGE and could just be links in the text", revise the settings page "to feel better and enable scrolling instead of it running off the screen".

## Seam probes

Run after all streams merge into `review/wave-11`:

1. The settings panel scrolls to its last row with the CAPTIONS group from #94 present (kittest).
2. Changing the audio track (#95) with the meters tap running (#132's tap start) keeps the meters live and frees the old tap pipe (extend the release loop if needed).
3. `pipe_stop_ends_thread_and_frees_socket` stays green on macOS CI after every merge into `review/wave-11`.

## RC step (user approved 2026-12-16)

Start by 05:00 PST at the latest, with whatever is green.

1. On `review/wave-11`: set `[workspace.package] version = "0.2.0-rc.1"`, update `Cargo.lock`, commit `docs: set the version to 0.2.0-rc.1`.
2. Wait for full CI on PR 109, long and package jobs included, on macOS and Windows. Fix red the usual way. Three rounds without green: stop, do not merge, push the user.
3. Retitle PR 109 to `Release v0.2.0-rc.1: wave 11`, update its body (the "Left out" table is stale: later commits fixed AV1, LibRaw and AJA), and mark it ready. Merge it with a **merge commit** (`gh pr merge 109 --merge`), never squash or rebase: one ticket is one commit.
4. Tag `v0.2.0-rc.1` on the merge commit, push the tag, and create a GitHub **prerelease** with the macOS `.app` zip and the Windows zip from the package jobs (`gh run download`). Release notes start with the disclosure line, list the tickets by number and title, and name what is not in it (deferred and skipped rows).

## Cleanup (after the rc is on main; user approved 2026-12-16)

1. Close each open PR into `integration/wave-11` whose head commit is an ancestor of `main`, with a comment `Shipped in v0.2.0-rc.1.` (disclosure line first). PR 76 (103): check its diff against main first; close only if nothing is missing, else list it in the report.
2. Close each ledger issue whose ticket commit is on `main` (rows marked `merged`, and #94, #95, #133, #134 if they shipped) with the same comment. Close specs #22 and #62 only when all their tickets are closed or deferred. Leave #127 and #128 open.
3. Delete remote branches whose tip is an ancestor of `main`: ticket, `claude/*`, `wave11/*`, `integration/wave-11`. Keep `main`, and any branch with an open PR or with commits not on `main`.
4. Archive finished anyplay sessions (those in Tracking agents, once their work is merged or recorded) and remove their clean worktrees with `git worktree remove` (no force). Keep the main checkout and the d68056 worktree. Do not touch sessions from other repos.

## Push the user

Send `PushNotification` (one line, under 200 characters) when:
- something needs the user (a question that blocks every remaining row, or CI on PR 109 stays red after three rounds);
- the rc is tagged, with the release URL;
- the run ends.

No pushes for routine progress.

## Deadline

Rc by 06:00 PST. Report and the `--stop` check by 07:00 PST.

## Report extras

Besides RUN.md phase 4: the rc release URL, the PRs and issues closed, branches deleted, sessions archived, worktrees removed and disk freed, and what the 126 and media-player sessions had uncommitted and what was done with it.
