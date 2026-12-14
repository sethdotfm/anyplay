# Builder brief

Shared instructions for agents that implement tickets. The orchestrator gives each agent its ticket list.

- Repo: /Users/seth/Desktop/anyplay. Read AGENTS.md, your ticket files, the SPEC sections and ADRs they cite, and spike/RESULTS.md where relevant.
- Rust: run `export PATH="/opt/homebrew/opt/rustup/bin:$PATH"` first. libmpv 0.42 at /opt/homebrew/opt/mpv. Full ffmpeg/ffprobe 9.1 in /opt/homebrew/bin, for tests and fixtures only.
- Other agents work in the same checkout at the same time. Edit only the files your tickets own. Never run `git add -A`, `git add .`, `git stash`, `git reset` or `git checkout` on paths you do not own. Never delete files you did not create.
- The cargo target dir is shared, so a build can wait on a lock. That is normal.
- One ticket is one commit. Never use `git commit --amend`, rebase or any history rewrite: other agents commit to the same branch. Stage only your owned paths (plus Cargo.lock if your dependency change altered it), then commit with the AGENTS.md message format, ending with a blank line and `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. If git reports index.lock, wait a few seconds and retry. Do not push.
- Before each commit: `cargo fmt --all`, then clippy on your crates with `-D warnings`, then your ticket's named tests. Use `cargo test -p <crate>`, not the whole workspace, unless the ticket says otherwise.
- Tests are the point. The user said the app must be very tested before they touch it. Test behaviour, edge cases and failure paths, not only the happy path. Never weaken or skip a test to get green. If a test cannot pass for a real reason, stop and report it.
- Keep it light. Add a dependency only when it clearly earns its weight. Say why in the commit body.
- Comments say why, not what. Short. No ticket numbers in code.
- If a ticket is wrong or conflicts with the spike or spec, do the sensible thing and say so in your report. Don't silently diverge.
- Report at the end: commits made (hash and subject), tests added, anything another ticket's owner must change, and open risks. Keep it short. No em dashes.
- Disk: a test once wrote a 44 GB file and filled the disk. Every ffmpeg or mpv command you run, in tests or by hand, must bound its output (`-t`, `-frames`, `--length`, or a finite input). Never use an unbounded lavfi source without `-t`. Check `df -h` before any big build. Do not create extra cargo target dirs.
