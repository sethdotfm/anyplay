# Overnight ledger, 2026-12-24

Status is the only truth. `merged` means merged into `integration/overnight-2026-12-24`, or for a plugin row that its PR is open with green CI, or for a report row that the report is complete.

Owner, during the run (about 08:12 UTC on 2026-12-24): the overall deadline is 09:00 PST (17:00 UTC). This wins over the 05:00 PST time for the draft PR in PLAN.md, which is now a target. The long group on that PR takes hours with one macOS runner, so open it as early as possible.

**Candidate, 10:04 UTC:** [PR 291](https://github.com/sethdotfm/anyplay/pull/291) holds all reviewed row PRs except #264, and the fixes. CI with `long` runs once there. GitHub cancels a macOS job that finds no runner after about 15 to 60 minutes; only those jobs are started again. The fix commits have their old number + 100 (201 is now 301).

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #177 | playback | running | claude/serene-heisenberg-745646 | PR 190 is open with the long label; reviewed, waits for CI |
| #178 | playback | running | claude/backward-play-162-c39037 | PR 264, the author lifted the hold; in the candidate |
| #184 | license | merged | claude/zen-lovelace-bsj7pe | PR 189 merged. The -Dgpl=false trial comes last |
| #176 | linux | running | claude/beautiful-mendel-ugglwd | PR 194 is open, reviewed and updated, waits for CI |
| #179 | ui | running | claude/wonderful-cannon-zf3p6n | PR 191 is open; reviewed. one session with #149, goes first |
| #149 | ui | running | local-158 | PR 292 is reviewed and merged into the candidate; its author ran the long group on Linux: 195 passed, 10 failed, each explained |
| #169 | panels | running | claude/confident-franklin-jq8ti9 | PR 234 is open; reviewed, waits for CI. Follow-ups in #266 |
| #180 | site | merged | claude/trusting-brahmagupta-q68kkj | PR 193 merged. Owner: SPEC 6.2 and the code disagree on the TRUE PEAK limit |
| #181 | site | running | claude/gallant-wright-n67n42 | PR 192 is open; reviewed; the MIT license and page.html are in |
| #182 | plugins | merged | claude/amazing-volta-pmhcwi | PR 2 of anyplay-decklink is open, CI run green; the SDK build and a real card are not proven |
| #183 | plugins | merged | claude/admiring-fermat-7kxtq8 | PR 2 of anyplay-ndi is open, CI run green; the SDK build is not proven |
| #185 | quality | merged |  | report only; closing summary posted |
| #186 | quality | merged |  | report complete; its PRs are in PR 291 |
| #187 | quality | running | claude/affectionate-pasteur-kob7yu | PR 301 and PR 302, both in the candidate |
| #188 | quality | merged |  | report posted; gaps are #283 to #290 |
| #137 | none | deferred |  | needs a trace from a Windows PC |
| #140 | none | deferred |  | needs a NotchLC alpha sample that is not client media |
| #127 | none | deferred |  | release needs the SDK and a check of its license terms |
| #128 | none | deferred |  | release needs the SDK and a check of its license terms |

## Findings that the run took or ranked

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #196 | findings | running | claude/overnight-candidate | fixed locally as commit 201, in PR 291|
| #197 | findings | running | claude/overnight-candidate | fixed locally as commit 200, in PR 291|
| #200 | findings | running | claude/overnight-candidate | fixed locally as commit 202, in PR 291|
| #201 | findings | running | claude/overnight-candidate | fixed locally as commit 203, in PR 291|
| #204 | findings | running | claude/overnight-candidate | fixed locally as commit 204, in PR 291|
| #205 | findings | running | claude/overnight-candidate | fixed locally as commit 205, in PR 291|
| #198 | findings | running | claude/overnight-candidate | fixed locally as commit 206, in PR 291|
| #202 | findings | merged | claude/brave-volta-lj7deg-207 | PR 220 merged |
| #203 | findings | running | claude/brave-volta-lj7deg-208 | PR 221 is open; reviewed, waits for CI |
| #195 | findings | deferred |  | P2: rare, cause not proven, no test can fail first. Question: may a decode error at the start of a file show later than now, if the cause is then sure? |
| #199 | findings | deferred |  | P1: COLOR CORRECTION does nothing. Question: remove the setting and the text until it works, or build it for each platform? |
| #206 | findings | deferred |  | P3: only a machine that builds the libraries again after a version change. A change in deps/ also starts a new native build on CI. Question: fix it after this run? |
| #207 | findings | running | claude/overnight-candidate | fixed locally as commit 247, in PR 291|
| #209 | findings | running | claude/brave-volta-lj7deg-230 | PR 236 is open; reviewed, waits for CI |
| #218 | findings | running | claude/overnight-candidate | fixed locally as commit 232, in PR 291|
| #217 | findings | running | claude/overnight-candidate | fixed locally as commit 233, in PR 291|
| #208 | findings | running | claude/overnight-candidate | fixer F, commit 234 |
| #210 | findings | running | claude/overnight-candidate | fixer F, commit 235 |
| #219 | findings | running | claude/overnight-candidate | fixed locally as commit 236 |
| #211 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #212 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #213 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #214 | findings | running | claude/overnight-candidate | commit 356; the scan part. Live meters still stop at the shortest track |
| #215 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #216 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #222 | findings | running | claude/overnight-candidate | fixed locally as commit 237, in PR 291|
| #230 | findings | running | claude/overnight-candidate | fixed locally as commit 238, in PR 291|
| #231 | findings | running | claude/overnight-candidate | fixed locally as commit 239, in PR 291|
| #232 | findings | running | claude/overnight-candidate | fixed locally as commit 240, in PR 291|
| #228 | findings | merged | claude/brave-volta-lj7deg-231 | PR 237 merged |
| #223 | findings | running | claude/overnight-candidate | fixed locally as commit 209,243, in PR 291|
| #229 | findings | running | claude/brave-volta-lj7deg-b2 | PR 282 has the log part; the rest waits for the owner |
| #225 | findings | running | claude/overnight-candidate | fixed locally as commit 242, in PR 291|
| #226 | findings | running | claude/overnight-candidate | fixer F, commit 244 |
| #227 | findings | running | claude/overnight-candidate | fixer F, commit 245 |
| #233 | findings | running | claude/overnight-candidate | fixed locally as commit 246, in PR 291|
| #224 | findings | deferred |  | P1 if true. Question: with two windows open on a Mac, does Cmd+Q close both? |
| #235 | findings | running | claude/overnight-candidate | measure.rs is in PR 267; the order in session.rs is fixed locally as commit 254 |
| #265 | findings | running | claude/overnight-candidate | fixed locally as commit 248: a patch of the pinned mpv, so all systems build the libraries again. 7.1 in MOV also had no sound |
| #246 | findings | running | claude/overnight-candidate | measure.rs is in PR 267; tap.rs is fixed locally as commit 249 |
| #242 | findings | running | claude/overnight-candidate | fixed locally as commit 250 |
| #251 | findings | running | claude/overnight-candidate | fixer F, commit 251 |
| #255 | findings | running | claude/overnight-candidate | fixer F, commit 252 |
| #252 | findings | running | claude/overnight-candidate | fixer F, commit 253 |
| #266 | findings | running | claude/overnight-candidate | fixer F, commit 255 |
| #238 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #239 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #240 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #241 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #243 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #244 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #245 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #247 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #248 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #249 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #250 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #253 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #256 | findings | running | claude/brave-volta-lj7deg | in PR 267; reviewed, waits for CI |
| #254 | findings | deferred |  | P2. Question: may the box of a timeline mark show the first marks that fit and one line with the number of the others? |
| #257 | findings | deferred |  | P2. Question: for a start timecode that cannot exist, show TIMECODE NOT SET, or count from the nearest that exists? |
| #258 | findings | deferred |  | P3. Question: refuse each IPv6 address without brackets? |
| #259 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #260 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #261 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #262 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #263 | findings | deferred |  | P3: suspicions, none proven |
| #268 | findings | running | claude/overnight-candidate | commit 357. INTEGRATED and TRUE PEAK are now computed in AnyPlay: name it to the owner |
| #269 | findings | running | claude/overnight-candidate | commit 358 |
| #270 | findings | running | claude/overnight-candidate | commit 359 |
| #276 | findings | running | claude/overnight-candidate | commit 360 |
| #280 | findings | running | claude/overnight-candidate | commit 361, test and SPEC only |
| #281 | findings | running | claude/overnight-candidate | commit 362 |
| #275 | findings | running | claude/overnight-candidate | commit 363 |
| #271 | findings | running | claude/overnight-candidate | commit 364 |
| #272 | findings | running | claude/overnight-candidate | commit 365 |
| #273 | findings | running | claude/overnight-candidate | commit 366 |
| #274 | findings | running | claude/overnight-candidate | commit 367 |
| #278 | findings | running | claude/overnight-candidate | commit 368 |
| #279 | findings | deferred | claude/overnight-fix-j | the proposed fix refuses pipes that open today. Question: refuse a pipe with no writer, or open each pipe off the window thread? |
| #277 | findings | running | claude/brave-volta-lj7deg-b2 | PR 282 |
| #283 | findings | running | claude/overnight-candidate | commit 371 |
| #284 | findings | running | claude/overnight-candidate | commit 370 |
| #285 | findings | deferred |  | SPEC must say which channels |
| #286 | findings | running | claude/overnight-candidate | in commit 362 |
| #287 | findings | running | claude/overnight-candidate | commit 372, the false mark. Question: must PLAY there stay stopped or start again? |
| #289 | findings | deferred |  | new message, design |
| #290 | findings | deferred |  | small points for the owner |
| #293 | findings | running | claude/overnight-candidate | commit 376, in the candidate |
| #294 | findings | running | claude/overnight-candidate | commit 377, in the candidate |
| #295 | findings | running | claude/overnight-candidate | commit 378, in the candidate |
| #296 | findings | running | claude/overnight-candidate | commit 373, in the candidate |
| #297 | findings | running | claude/overnight-candidate | commit 374, in the candidate |
| #298 | findings | running | claude/overnight-candidate | commit 380, in the candidate |
| #299 | findings | running | claude/overnight-candidate | commit 375, in the candidate; open: message when a new window cannot start |
| #300 | findings | running | claude/overnight-candidate | commits 379 and 380, in the candidate |
| #303 | findings | running | claude/overnight-candidate | commit 390, in the candidate: a second patch of the pinned mpv |
| #304 | findings | running | claude/overnight-candidate-2 | commit 385, second candidate. Not tested: does the caution clear when the device returns |
| #305 | findings | running | claude/overnight-candidate-2 | commit 393, second candidate |
| #306 | findings | running | claude/overnight-candidate-2 | commit 386, second candidate |
| #307 | findings | running | claude/overnight-candidate-2 | commit 388, second candidate; the change of the channel count waits for the owner |
| #308 | findings | running | claude/overnight-candidate-2 | commit 394, second candidate |
| #309 | findings | running | claude/overnight-candidate-2 | commit 387, second candidate |
| #310 | findings | deferred |  | P3, new readout. Question: must the fact strip of a stream show the format, or only the tabs as SPEC 5.3 says? |
| #311 | findings | running | claude/overnight-candidate-2 | commits 391 and 392 in the candidate, 395 in the second. Question: must fullscreen say NO SIGNAL when a stream stops? |
| #312 | findings | running | claude/overnight-candidate-2 | commit 384, second candidate |
