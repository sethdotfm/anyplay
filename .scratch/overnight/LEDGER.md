# Overnight ledger, 2026-12-24

Status is the only truth. `merged` means merged into `integration/overnight-2026-12-24`, or for a plugin row that its PR is open with green CI, or for a report row that the report is complete.

Owner, during the run (about 08:12 UTC on 2026-12-24): the overall deadline is 09:00 PST (17:00 UTC). This wins over the 05:00 PST time for the draft PR in PLAN.md, which is now a target. The long group on that PR takes hours with one macOS runner, so open it as early as possible.

**Candidate, 10:04 UTC:** [PR 291](https://github.com/sethdotfm/anyplay/pull/291) holds all reviewed row PRs except #264, and the fixes. CI with `long` runs once there. GitHub cancels a macOS job that finds no runner after about 15 to 60 minutes; only those jobs are started again. The fix commits have their old number + 100 (201 is now 301).

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #177 | playback | deferred | claude/serene-heisenberg-745646 | PR 190 reviewed, in PR 291, waits for its long group on macOS |
| #178 | playback | deferred | claude/overnight-ring | PR 264 is in PR 291, and commit 399 takes the ring out: two long tests fail with it on machines with no hardware decode |
| #184 | license | merged | claude/zen-lovelace-bsj7pe | PR 189 merged. The -Dgpl=false trial comes last |
| #176 | linux | deferred | claude/beautiful-mendel-ugglwd | PR 194 reviewed, in PR 291, waits for its long group on macOS |
| #179 | ui | deferred | claude/wonderful-cannon-zf3p6n | PR 191 reviewed. one session with #149, goes first, reviewed, in PR 291, waits for its long group on macOS |
| #149 | ui | deferred | local-158 | PR 292 is reviewed; its author ran the long group on Linux: 195 passed, 10 failed, each explained, reviewed, in PR 291, waits for its long group on macOS |
| #169 | panels | deferred | claude/confident-franklin-jq8ti9 | PR 234 reviewed. Follow-ups in #266, reviewed, in PR 291, waits for its long group on macOS |
| #180 | site | merged | claude/trusting-brahmagupta-q68kkj | PR 193 merged. Owner: SPEC 6.2 and the code disagree on the TRUE PEAK limit |
| #181 | site | deferred | claude/gallant-wright-n67n42 | PR 192 reviewed; the MIT license and page.html are in, reviewed, in PR 291, waits for its long group on macOS |
| #182 | plugins | merged | claude/amazing-volta-pmhcwi | PR 2 of anyplay-decklink is open, CI run green; the SDK build and a real card are not proven |
| #183 | plugins | merged | claude/admiring-fermat-7kxtq8 | PR 2 of anyplay-ndi is open, CI run green; the SDK build is not proven |
| #185 | quality | merged |  | report only; closing summary posted |
| #186 | quality | merged |  | report complete; its PRs are in PR 291 |
| #187 | quality | deferred | claude/affectionate-pasteur-kob7yu | PR 301 and PR 302, reviewed, in PR 291, waits for its long group on macOS |
| #188 | quality | merged |  | report posted; gaps are #283 to #290 |
| #137 | none | deferred |  | needs a trace from a Windows PC |
| #140 | none | deferred |  | needs a NotchLC alpha sample that is not client media |
| #127 | none | deferred |  | release needs the SDK and a check of its license terms |
| #128 | none | deferred |  | release needs the SDK and a check of its license terms |

## Findings that the run took or ranked

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #196 | findings | deferred | claude/overnight-candidate | commit 301, reviewed, in PR 291, waits for its long group on macOS |
| #197 | findings | deferred | claude/overnight-candidate | commit 300, reviewed, in PR 291, waits for its long group on macOS |
| #200 | findings | deferred | claude/overnight-candidate | commit 302, reviewed, in PR 291, waits for its long group on macOS |
| #201 | findings | deferred | claude/overnight-candidate | commit 303, reviewed, in PR 291, waits for its long group on macOS |
| #204 | findings | deferred | claude/overnight-candidate | commit 304, reviewed, in PR 291, waits for its long group on macOS |
| #205 | findings | deferred | claude/overnight-candidate | commit 305, reviewed, in PR 291, waits for its long group on macOS |
| #198 | findings | deferred | claude/overnight-candidate | commit 306, reviewed, in PR 291, waits for its long group on macOS |
| #202 | findings | merged | claude/brave-volta-lj7deg-207 | PR 220 merged |
| #203 | findings | deferred | claude/brave-volta-lj7deg-208 | PR 221 reviewed, in PR 291, waits for its long group on macOS |
| #195 | findings | deferred |  | P2: rare, cause not proven, no test can fail first. Question: may a decode error at the start of a file show later than now, if the cause is then sure? |
| #199 | findings | deferred |  | P1: COLOR CORRECTION does nothing. Question: remove the setting and the text until it works, or build it for each platform? |
| #206 | findings | deferred |  | P3: only a machine that builds the libraries again after a version change. A change in deps/ also starts a new native build on CI. Question: fix it after this run? |
| #207 | findings | deferred | claude/overnight-candidate | commit 347, reviewed, in PR 291, waits for its long group on macOS |
| #209 | findings | deferred | claude/brave-volta-lj7deg-230 | PR 236 reviewed, in PR 291, waits for its long group on macOS |
| #218 | findings | deferred | claude/overnight-candidate | commit 332, reviewed, in PR 291, waits for its long group on macOS |
| #217 | findings | deferred | claude/overnight-candidate | commit 333, reviewed, in PR 291, waits for its long group on macOS |
| #208 | findings | deferred | claude/overnight-candidate | commit 334, reviewed, in PR 291, waits for its long group on macOS |
| #210 | findings | deferred | claude/overnight-candidate | commit 335, reviewed, in PR 291, waits for its long group on macOS |
| #219 | findings | deferred | claude/overnight-candidate | commit 336, reviewed, in PR 291, waits for its long group on macOS |
| #211 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #212 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #213 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #214 | findings | deferred | claude/overnight-candidate | commit 356; the scan part. Live meters still stop at the shortest track, reviewed, in PR 291, waits for its long group on macOS |
| #215 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #216 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #222 | findings | deferred | claude/overnight-candidate | commit 337, reviewed, in PR 291, waits for its long group on macOS |
| #230 | findings | deferred | claude/overnight-candidate | commit 338, reviewed, in PR 291, waits for its long group on macOS |
| #231 | findings | deferred | claude/overnight-candidate | commit 339, reviewed, in PR 291, waits for its long group on macOS |
| #232 | findings | deferred | claude/overnight-candidate | commit 340, reviewed, in PR 291, waits for its long group on macOS |
| #228 | findings | merged | claude/brave-volta-lj7deg-231 | PR 237 merged |
| #223 | findings | deferred | claude/overnight-candidate | commit 309,343, reviewed, in PR 291, waits for its long group on macOS |
| #229 | findings | deferred | claude/brave-volta-lj7deg-b2 | PR 282 has the log part; the rest waits for the owner, reviewed, in PR 291, waits for its long group on macOS |
| #225 | findings | deferred | claude/overnight-candidate | commit 342, reviewed, in PR 291, waits for its long group on macOS |
| #226 | findings | deferred | claude/overnight-candidate | commit 344, reviewed, in PR 291, waits for its long group on macOS |
| #227 | findings | deferred | claude/overnight-candidate | commit 345, reviewed, in PR 291, waits for its long group on macOS |
| #233 | findings | deferred | claude/overnight-candidate | commit 346, reviewed, in PR 291, waits for its long group on macOS |
| #224 | findings | deferred |  | P1 if true. Question: with two windows open on a Mac, does Cmd+Q close both? |
| #235 | findings | deferred | claude/overnight-candidate | measure.rs is in PR 267; the order in session.rs is commit 354, reviewed, in PR 291, waits for its long group on macOS |
| #265 | findings | deferred | claude/overnight-candidate | commit 348: a patch of the pinned mpv, so all systems build the libraries again. 7.1 in MOV also had no sound, reviewed, in PR 291, waits for its long group on macOS |
| #246 | findings | deferred | claude/overnight-candidate | measure.rs is in PR 267; tap.rs is commit 349, reviewed, in PR 291, waits for its long group on macOS |
| #242 | findings | deferred | claude/overnight-candidate | commit 350, reviewed, in PR 291, waits for its long group on macOS |
| #251 | findings | deferred | claude/overnight-candidate | commit 351, reviewed, in PR 291, waits for its long group on macOS |
| #255 | findings | deferred | claude/overnight-candidate | commit 352, reviewed, in PR 291, waits for its long group on macOS |
| #252 | findings | deferred | claude/overnight-candidate | commit 353, reviewed, in PR 291, waits for its long group on macOS |
| #266 | findings | deferred | claude/overnight-candidate | commit 355, reviewed, in PR 291, waits for its long group on macOS |
| #238 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #239 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #240 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #241 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #243 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #244 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #245 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #247 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #248 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #249 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #250 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #253 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #256 | findings | deferred | claude/brave-volta-lj7deg | in PR 267; reviewed, in PR 291, waits for its long group on macOS |
| #254 | findings | deferred |  | P2. Question: may the box of a timeline mark show the first marks that fit and one line with the number of the others? |
| #257 | findings | deferred |  | P2. Question: for a start timecode that cannot exist, show TIMECODE NOT SET, or count from the nearest that exists? |
| #258 | findings | deferred |  | P3. Question: refuse each IPv6 address without brackets? |
| #259 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #260 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #261 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #262 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #263 | findings | deferred |  | P3: suspicions, none proven |
| #268 | findings | deferred | claude/overnight-candidate | commit 357. INTEGRATED and TRUE PEAK are now computed in AnyPlay: name it to the owner, reviewed, in PR 291, waits for its long group on macOS |
| #269 | findings | deferred | claude/overnight-candidate | commit 358, reviewed, in PR 291, waits for its long group on macOS |
| #270 | findings | deferred | claude/overnight-candidate | commit 359, reviewed, in PR 291, waits for its long group on macOS |
| #276 | findings | deferred | claude/overnight-candidate | commit 360, reviewed, in PR 291, waits for its long group on macOS |
| #280 | findings | deferred | claude/overnight-candidate | commit 361, test and SPEC only, reviewed, in PR 291, waits for its long group on macOS |
| #281 | findings | deferred | claude/overnight-candidate | commit 362, reviewed, in PR 291, waits for its long group on macOS |
| #275 | findings | deferred | claude/overnight-candidate | commit 363, reviewed, in PR 291, waits for its long group on macOS |
| #271 | findings | deferred | claude/overnight-candidate | commit 364, reviewed, in PR 291, waits for its long group on macOS |
| #272 | findings | deferred | claude/overnight-candidate | commit 365, reviewed, in PR 291, waits for its long group on macOS |
| #273 | findings | deferred | claude/overnight-candidate | commit 366, reviewed, in PR 291, waits for its long group on macOS |
| #274 | findings | deferred | claude/overnight-candidate | commit 367, reviewed, in PR 291, waits for its long group on macOS |
| #278 | findings | deferred | claude/overnight-candidate | commit 368, reviewed, in PR 291, waits for its long group on macOS |
| #279 | findings | deferred | claude/overnight-fix-j | the proposed fix refuses pipes that open today. Question: refuse a pipe with no writer, or open each pipe off the window thread? |
| #277 | findings | deferred | claude/brave-volta-lj7deg-b2 | PR 282, reviewed, in PR 291, waits for its long group on macOS |
| #283 | findings | deferred | claude/overnight-candidate | commit 371, reviewed, in PR 291, waits for its long group on macOS |
| #284 | findings | deferred | claude/overnight-candidate | commit 370, reviewed, in PR 291, waits for its long group on macOS |
| #285 | findings | deferred |  | SPEC must say which channels |
| #286 | findings | deferred | claude/overnight-candidate | in commit 362, reviewed, in PR 291, waits for its long group on macOS |
| #287 | findings | deferred | claude/overnight-candidate | commit 372, the false mark. Question: must PLAY there stay stopped or start again?, reviewed, in PR 291, waits for its long group on macOS |
| #289 | findings | deferred |  | new message, design |
| #290 | findings | deferred |  | small points for the owner |
| #293 | findings | deferred | claude/overnight-candidate | commit 376, reviewed, in PR 291, waits for its long group on macOS |
| #294 | findings | deferred | claude/overnight-candidate | commit 377, reviewed, in PR 291, waits for its long group on macOS |
| #295 | findings | deferred | claude/overnight-candidate | commit 378, reviewed, in PR 291, waits for its long group on macOS |
| #296 | findings | deferred | claude/overnight-candidate | commit 373, reviewed, in PR 291, waits for its long group on macOS |
| #297 | findings | deferred | claude/overnight-candidate | commit 374, reviewed, in PR 291, waits for its long group on macOS |
| #298 | findings | deferred | claude/overnight-candidate | commit 380, reviewed, in PR 291, waits for its long group on macOS |
| #299 | findings | deferred | claude/overnight-candidate | commit 375; open: message when a new window cannot start, reviewed, in PR 291, waits for its long group on macOS |
| #300 | findings | deferred | claude/overnight-candidate | commits 379 and 380, reviewed, in PR 291, waits for its long group on macOS |
| #303 | findings | deferred | claude/overnight-candidate | commit 390: a second patch of the pinned mpv, reviewed, in PR 291, waits for its long group on macOS |
| #304 | findings | deferred | claude/overnight-candidate | commit 385. Not tested: does the caution clear when the device returns, reviewed, in PR 291, waits for its long group on macOS |
| #305 | findings | deferred | claude/overnight-candidate | commit 393, reviewed, in PR 291, waits for its long group on macOS |
| #306 | findings | deferred | claude/overnight-candidate | commit 386, reviewed, in PR 291, waits for its long group on macOS |
| #307 | findings | deferred | claude/overnight-candidate | commit 388; the change of the channel count waits for the owner, reviewed, in PR 291, waits for its long group on macOS |
| #308 | findings | deferred | claude/overnight-candidate | commit 394, reviewed, in PR 291, waits for its long group on macOS |
| #309 | findings | deferred | claude/overnight-candidate | commit 387, reviewed, in PR 291, waits for its long group on macOS |
| #310 | findings | deferred |  | P3, new readout. Question: must the fact strip of a stream show the format, or only the tabs as SPEC 5.3 says? |
| #311 | findings | deferred | claude/overnight-candidate | commits 391 and 392, and 395. Question: must fullscreen say NO SIGNAL when a stream stops?, reviewed, in PR 291, waits for its long group on macOS |
| #312 | findings | deferred | claude/overnight-candidate | commit 384, reviewed, in PR 291, waits for its long group on macOS |
