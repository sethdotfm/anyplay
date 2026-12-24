# Overnight ledger, 2026-12-24

Status is the only truth. `merged` means merged into `integration/overnight-2026-12-24`, or for a plugin row that its PR is open with green CI, or for a report row that the report is complete.

Owner, during the run (about 08:12 UTC on 2026-12-24): the overall deadline is 09:00 PST (17:00 UTC). This wins over the 05:00 PST time for the draft PR in PLAN.md, which is now a target. The long group on that PR takes hours with one macOS runner, so open it as early as possible.

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #177 | playback | running | claude/serene-heisenberg-745646 | PR 190 is open with the long label; reviewed, waits for CI |
| #178 | playback | running | claude/162-* | session on the owner's Mac; blocks nothing |
| #184 | license | merged | claude/zen-lovelace-bsj7pe | PR 189 merged. The -Dgpl=false trial comes last |
| #176 | linux | running | claude/beautiful-mendel-ugglwd | PR 194 is open, reviewed and updated, waits for CI |
| #179 | ui | running | claude/wonderful-cannon-zf3p6n | PR 191 is open; reviewed. one session with #149, goes first |
| #149 | ui | running |  | the rest of ticket 158, after #179 |
| #169 | panels | running | claude/confident-franklin-jq8ti9 | PR 234 is open, in review |
| #180 | site | running | claude/trusting-brahmagupta-q68kkj | PR 193 is open; reviewed. Owner: SPEC 6.2 and the code disagree on the TRUE PEAK limit |
| #181 | site | running | claude/gallant-wright-n67n42 | PR 192 is open; reviewed; the MIT license and page.html are in |
| #182 | plugins | running |  | in sethdotfm/anyplay-decklink |
| #183 | plugins | running |  | in sethdotfm/anyplay-ndi |
| #185 | quality | running |  | report only |
| #186 | quality | running |  |  |
| #187 | quality | running |  |  |
| #188 | quality | todo |  | no session: the orchestrator starts a subagent when #169 can be built, 09:30 UTC at the latest |
| #137 | none | deferred |  | needs a trace from a Windows PC |
| #140 | none | deferred |  | needs a NotchLC alpha sample that is not client media |
| #127 | none | deferred |  | release needs the SDK and a check of its license terms |
| #128 | none | deferred |  | release needs the SDK and a check of its license terms |

## Findings that the run took or ranked

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #196 | findings | running | claude/overnight-fix-a | fixer A, commit 201 |
| #197 | findings | running | claude/overnight-fix-a | fixer A, commit 200 |
| #200 | findings | running | claude/overnight-fix-a | fixer A, commit 202 |
| #201 | findings | running | claude/overnight-fix-a | fixer A, commit 203 |
| #204 | findings | running | claude/overnight-fix-b | fixer B, commit 204 |
| #205 | findings | running | claude/overnight-fix-b | fixer B, commit 205 |
| #198 | findings | running | claude/overnight-fix-b | fixer B, commit 206 |
| #202 | findings | running | claude/brave-volta-lj7deg-207 | PR 220 is open; reviewed, waits for CI |
| #203 | findings | running | claude/brave-volta-lj7deg-208 | PR 221 is open; reviewed, waits for CI |
| #195 | findings | deferred |  | P2: rare, cause not proven, no test can fail first. Question: may a decode error at the start of a file show later than now, if the cause is then sure? |
| #199 | findings | deferred |  | P1: COLOR CORRECTION does nothing. Question: remove the setting and the text until it works, or build it for each platform? |
| #206 | findings | deferred |  | P3: only a machine that builds the libraries again after a version change. A change in deps/ also starts a new native build on CI. Question: fix it after this run? |
| #207 | findings | running | claude/overnight-fix-b | fixer B, commit 230 |
| #209 | findings | running | claude/brave-volta-lj7deg-230 | PR 236 is open; reviewed, waits for CI |
| #218 | findings | running | claude/overnight-fix-c | fixer C, commit 232 |
| #217 | findings | running | claude/overnight-fix-c | fixer C, commit 233 |
| #208 | findings | todo |  | commit 234, after #169 is merged |
| #210 | findings | todo |  | commit 235, after #169 is merged |
| #219 | findings | todo |  | commit 236, after #169 is merged |
| #211 | findings | running |  | given to the session of #186, one PR for scan.rs and graph.rs |
| #212 | findings | running |  | given to the session of #186, one PR for scan.rs and graph.rs |
| #213 | findings | running |  | given to the session of #186, one PR for scan.rs and graph.rs |
| #214 | findings | running |  | given to the session of #186, one PR for scan.rs and graph.rs |
| #215 | findings | running |  | given to the session of #186, one PR for scan.rs and graph.rs |
| #216 | findings | running |  | given to the session of #186, one PR for scan.rs and graph.rs |
| #222 | findings | running | claude/overnight-fix-d | fixer D, commit 237 |
| #230 | findings | running | claude/overnight-fix-d | fixer D, commit 238 |
| #231 | findings | running | claude/overnight-fix-d | fixer D, commit 239 |
| #232 | findings | running | claude/overnight-fix-d | fixer D, commit 240 |
| #228 | findings | running | claude/brave-volta-lj7deg-231 | PR 237 is open; reviewed, waits for CI |
| #223 | findings | running | claude/overnight-fix-a | fixer A, commits 209 and 243 |
| #229 | findings | running |  | security, given to the session of #185 and #186, commit 216 |
| #225 | findings | todo |  | commit 242, after fixers A and D |
| #226 | findings | todo |  | commit 244, after #169 is merged |
| #227 | findings | todo |  | commit 245, after #169 is merged |
| #233 | findings | todo |  | commit 246, after fixers A and D; the open path waits for the owner |
| #224 | findings | deferred |  | P1 if true. Question: with two windows open on a Mac, does Cmd+Q close both? |
| #235 | findings | running |  | the session of #186; the sort order in session.rs is open |
