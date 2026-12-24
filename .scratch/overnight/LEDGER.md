# Overnight ledger, 2026-12-24

Status is the only truth. `merged` means merged into `integration/overnight-2026-12-24`, or for a plugin row that its PR is open with green CI, or for a report row that the report is complete.

Owner, during the run (about 08:12 UTC on 2026-12-24): the overall deadline is 09:00 PST (17:00 UTC). This wins over the 05:00 PST time for the draft PR in PLAN.md, which is now a target. The long group on that PR takes hours with one macOS runner, so open it as early as possible.

**Candidate, 10:04 UTC:** [PR 291](https://github.com/sethdotfm/anyplay/pull/291) holds all reviewed row PRs except #264, and the fixes. CI with `long` runs once there. GitHub cancels a macOS job that finds no runner after about 15 to 60 minutes; only those jobs are started again. The fix commits have their old number + 100 (201 is now 301).

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #177 | playback | merged | claude/serene-heisenberg-745646 | PR 190 reviewed, merged with PR 291 |
| #178 | playback | deferred | claude/overnight-ring | PR 264 merged with PR 291, and commit 399 takes the ring out, PR 314 brings it back: two long tests fail with it on machines with no hardware decode |
| #184 | license | merged | claude/zen-lovelace-bsj7pe | PR 189 merged. The -Dgpl=false build was not done |
| #176 | linux | merged | claude/beautiful-mendel-ugglwd | PR 194 reviewed, merged with PR 291 |
| #179 | ui | merged | claude/wonderful-cannon-zf3p6n | PR 191 reviewed. one session with #149, goes first, merged with PR 291 |
| #149 | ui | merged | local-158 | PR 292 is reviewed; its author ran the long group on Linux: 195 passed, 10 failed, each explained, merged with PR 291 |
| #169 | panels | merged | claude/confident-franklin-jq8ti9 | PR 234 reviewed. Follow-ups in #266, merged with PR 291 |
| #180 | site | merged | claude/trusting-brahmagupta-q68kkj | PR 193 merged. Owner: SPEC 6.2 and the code disagree on the TRUE PEAK limit |
| #181 | site | merged | claude/gallant-wright-n67n42 | PR 192 reviewed; the MIT license and page.html are in, merged with PR 291 |
| #182 | plugins | merged | claude/amazing-volta-pmhcwi | PR 2 of anyplay-decklink is open, CI run green; the SDK build and a real card are not proven |
| #183 | plugins | merged | claude/admiring-fermat-7kxtq8 | PR 2 of anyplay-ndi is open, CI run green; the SDK build is not proven |
| #185 | quality | merged |  | report only; closing summary posted |
| #186 | quality | merged |  | report complete; its PRs are in PR 291 |
| #187 | quality | merged | claude/affectionate-pasteur-kob7yu | PR 301 and PR 302, merged with PR 291 |
| #188 | quality | merged |  | report posted; gaps are #283 to #290 |
| #137 | none | deferred |  | needs a trace from a Windows PC |
| #140 | none | deferred |  | needs a NotchLC alpha sample that is not client media |
| #127 | none | deferred |  | release needs the SDK and a check of its license terms |
| #128 | none | deferred |  | release needs the SDK and a check of its license terms |

## Findings that the run took or ranked

| # | stream | status | branch | notes |
|---|---|---|---|---|
| #196 | findings | merged | claude/overnight-candidate | commit 301, merged with PR 291 |
| #197 | findings | merged | claude/overnight-candidate | commit 300, merged with PR 291 |
| #200 | findings | merged | claude/overnight-candidate | commit 302, merged with PR 291 |
| #201 | findings | merged | claude/overnight-candidate | commit 303, merged with PR 291 |
| #204 | findings | merged | claude/overnight-candidate | commit 304, merged with PR 291 |
| #205 | findings | merged | claude/overnight-candidate | commit 305, merged with PR 291 |
| #198 | findings | merged | claude/overnight-candidate | commit 306, merged with PR 291 |
| #202 | findings | merged | claude/brave-volta-lj7deg-207 | PR 220 merged |
| #203 | findings | merged | claude/brave-volta-lj7deg-208 | PR 221 reviewed, merged with PR 291 |
| #195 | findings | deferred |  | P2: rare, cause not proven, no test can fail first. Question: may a decode error at the start of a file show later than now, if the cause is then sure? |
| #199 | findings | deferred |  | P1: COLOR CORRECTION does nothing. Question: remove the setting and the text until it works, or build it for each platform? |
| #206 | findings | deferred |  | P3: only a machine that builds the libraries again after a version change. A change in deps/ also starts a new native build on CI. Question: fix it after this run? |
| #207 | findings | merged | claude/overnight-candidate | commit 347, merged with PR 291 |
| #209 | findings | merged | claude/brave-volta-lj7deg-230 | PR 236 reviewed, merged with PR 291 |
| #218 | findings | merged | claude/overnight-candidate | commit 332, merged with PR 291 |
| #217 | findings | merged | claude/overnight-candidate | commit 333, merged with PR 291 |
| #208 | findings | merged | claude/overnight-candidate | commit 334, merged with PR 291 |
| #210 | findings | merged | claude/overnight-candidate | commit 335, merged with PR 291 |
| #219 | findings | merged | claude/overnight-candidate | commit 336, merged with PR 291 |
| #211 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #212 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #213 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #214 | findings | merged | claude/overnight-candidate | commit 356; the scan part. Live meters still stop at the shortest track, merged with PR 291 |
| #215 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #216 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #222 | findings | merged | claude/overnight-candidate | commit 337, merged with PR 291 |
| #230 | findings | merged | claude/overnight-candidate | commit 338, merged with PR 291 |
| #231 | findings | merged | claude/overnight-candidate | commit 339, merged with PR 291 |
| #232 | findings | merged | claude/overnight-candidate | commit 340, merged with PR 291 |
| #228 | findings | merged | claude/brave-volta-lj7deg-231 | PR 237 merged |
| #223 | findings | merged | claude/overnight-candidate | commit 309,343, merged with PR 291 |
| #229 | findings | merged | claude/brave-volta-lj7deg-b2 | PR 282 has the log part; the rest waits for the owner, merged with PR 291 |
| #225 | findings | merged | claude/overnight-candidate | commit 342, merged with PR 291 |
| #226 | findings | merged | claude/overnight-candidate | commit 344, merged with PR 291 |
| #227 | findings | merged | claude/overnight-candidate | commit 345, merged with PR 291 |
| #233 | findings | merged | claude/overnight-candidate | commit 346, merged with PR 291 |
| #224 | findings | deferred |  | P1 if true. Question: with two windows open on a Mac, does Cmd+Q close both? |
| #235 | findings | merged | claude/overnight-candidate | measure.rs is in PR 267; the order in session.rs is commit 354, merged with PR 291 |
| #265 | findings | merged | claude/overnight-candidate | commit 348: a patch of the pinned mpv, so all systems build the libraries again. 7.1 in MOV also had no sound, merged with PR 291 |
| #246 | findings | merged | claude/overnight-candidate | measure.rs is in PR 267; tap.rs is commit 349, merged with PR 291 |
| #242 | findings | merged | claude/overnight-candidate | commit 350, merged with PR 291 |
| #251 | findings | merged | claude/overnight-candidate | commit 351, merged with PR 291 |
| #255 | findings | merged | claude/overnight-candidate | commit 352, merged with PR 291 |
| #252 | findings | merged | claude/overnight-candidate | commit 353, merged with PR 291 |
| #266 | findings | merged | claude/overnight-candidate | commit 355, merged with PR 291 |
| #238 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #239 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #240 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #241 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #243 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #244 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #245 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #247 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #248 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #249 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #250 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #253 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #256 | findings | merged | claude/brave-volta-lj7deg | in PR 267; reviewed, merged with PR 291 |
| #254 | findings | deferred |  | P2. Question: may the box of a timeline mark show the first marks that fit and one line with the number of the others? |
| #257 | findings | deferred |  | P2. Question: for a start timecode that cannot exist, show TIMECODE NOT SET, or count from the nearest that exists? |
| #258 | findings | deferred |  | P3. Question: refuse each IPv6 address without brackets? |
| #259 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #260 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #261 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #262 | findings | deferred |  | P3: a list of small faults, many only by reading |
| #263 | findings | deferred |  | P3: suspicions, none proven |
| #268 | findings | merged | claude/overnight-candidate | commit 357. INTEGRATED and TRUE PEAK are now computed in AnyPlay: name it to the owner, merged with PR 291 |
| #269 | findings | merged | claude/overnight-candidate | commit 358, merged with PR 291 |
| #270 | findings | merged | claude/overnight-candidate | commit 359, merged with PR 291 |
| #276 | findings | merged | claude/overnight-candidate | commit 360, merged with PR 291 |
| #280 | findings | merged | claude/overnight-candidate | commit 361, test and SPEC only, merged with PR 291 |
| #281 | findings | merged | claude/overnight-candidate | commit 362, merged with PR 291 |
| #275 | findings | merged | claude/overnight-candidate | commit 363, merged with PR 291 |
| #271 | findings | merged | claude/overnight-candidate | commit 364, merged with PR 291 |
| #272 | findings | merged | claude/overnight-candidate | commit 365, merged with PR 291 |
| #273 | findings | merged | claude/overnight-candidate | commit 366, merged with PR 291 |
| #274 | findings | merged | claude/overnight-candidate | commit 367, merged with PR 291 |
| #278 | findings | merged | claude/overnight-candidate | commit 368, merged with PR 291 |
| #279 | findings | deferred | claude/overnight-fix-j | the proposed fix refuses pipes that open today. Question: refuse a pipe with no writer, or open each pipe off the window thread? |
| #277 | findings | merged | claude/brave-volta-lj7deg-b2 | PR 282, merged with PR 291 |
| #283 | findings | merged | claude/overnight-candidate | commit 371, merged with PR 291 |
| #284 | findings | merged | claude/overnight-candidate | commit 370, merged with PR 291 |
| #285 | findings | deferred |  | SPEC must say which channels |
| #286 | findings | merged | claude/overnight-candidate | in commit 362, merged with PR 291 |
| #287 | findings | merged | claude/overnight-candidate | commit 372, the false mark. Question: must PLAY there stay stopped or start again?, merged with PR 291 |
| #289 | findings | deferred |  | new message, design |
| #290 | findings | deferred |  | small points for the owner |
| #293 | findings | merged | claude/overnight-candidate | commit 376, merged with PR 291 |
| #294 | findings | merged | claude/overnight-candidate | commit 377, merged with PR 291 |
| #295 | findings | merged | claude/overnight-candidate | commit 378, merged with PR 291 |
| #296 | findings | merged | claude/overnight-candidate | commit 373, merged with PR 291 |
| #297 | findings | merged | claude/overnight-candidate | commit 374, merged with PR 291 |
| #298 | findings | merged | claude/overnight-candidate | commit 380, merged with PR 291 |
| #299 | findings | merged | claude/overnight-candidate | commit 375; open: message when a new window cannot start, merged with PR 291 |
| #300 | findings | merged | claude/overnight-candidate | commits 379 and 380, merged with PR 291 |
| #303 | findings | merged | claude/overnight-candidate | commit 390: a second patch of the pinned mpv, merged with PR 291 |
| #304 | findings | merged | claude/overnight-candidate | commit 385. Not tested: does the caution clear when the device returns, merged with PR 291 |
| #305 | findings | merged | claude/overnight-candidate | commit 393, merged with PR 291 |
| #306 | findings | merged | claude/overnight-candidate | commit 386, merged with PR 291 |
| #307 | findings | merged | claude/overnight-candidate | commit 388; the change of the channel count waits for the owner, merged with PR 291 |
| #308 | findings | merged | claude/overnight-candidate | commit 394, merged with PR 291 |
| #309 | findings | merged | claude/overnight-candidate | commit 387, merged with PR 291 |
| #310 | findings | deferred |  | P3, new readout. Question: must the fact strip of a stream show the format, or only the tabs as SPEC 5.3 says? |
| #311 | findings | merged | claude/overnight-candidate | commits 391 and 392, and 395. Question: must fullscreen say NO SIGNAL when a stream stops?, merged with PR 291 |
| #312 | findings | merged | claude/overnight-candidate | commit 384, merged with PR 291 |
