# 079 Rename MEASURE to ANALYZE and move it to the top bar

## Goal

The operator starts the jobs from an ANALYZE button in the top bar, and the word family is ANALYZE everywhere.

## Design

- Renames: MEASURE FILE to ANALYZE FILE, MEASURED to ANALYZED, MEASUREMENT FAILED to ANALYSIS FAILED, the help line. Add analyze, analyzed and analysis to `approved_words.txt`, and move "analyse" out of the not-used column in SPEC 7.13. (Open question 7 asks the product owner to confirm ANALYZED and ANALYSIS FAILED; follow the revision until answered.)
- A 280 px slot in the top bar holds ANALYZE with a caret. Its menu has ANALYZE FILE with the file length and ANALYZE RANGE, which stays disabled until ticket 087.
- During the jobs the slot shows the job name, the percentage and CANCEL, and keeps its width. The slot is empty in live mode and in the empty state. The analyze button leaves the FILE tab; its results stay there.
- ONE FILE ONLY becomes a 10 s `status-warn` notice after the summary, not a sidebar entry.
- Revision section C, Top bar.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/top_bar.rs` (analyze slot), `crates/ui/src/panels/file_tab.rs` (button removal)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`
- `crates/app/src/app.rs`, `crates/app/src/jobs*.rs` (labels and wiring only)
- `docs/SPEC.md` 7.3, 7.13, 8, 9, `docs/GLOSSARY.md` (Job), `DESIGN.md`

## Depends on

078 (both edit `top_bar.rs`).

## Parallel with

075, 076, 077.

## Acceptance tests

- `labels_use_approved_words`
- `no_label_says_measure`
- `analyze_button_is_in_top_bar`
- `analyze_menu_shows_file_length`
- `analyze_progress_keeps_slot_width`
- `analyze_slot_is_empty_in_live_mode`
- `one_file_only_shows_in_top_bar`
