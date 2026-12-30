# 177 License the source as MIT and state what the packages must be

## Goal

AnyPlay's own source has the most permissive license that its libraries allow, and every place that states a license agrees with what the packages contain.

## Design

- `LICENSE` is the MIT text and `Cargo.toml` says `MIT`. Patches in `deps/patches` and the fonts keep their own licenses.
- The packages stay under GPL 3 while they contain libmpv built with `-Dgpl=true`. `README.md` and `THIRD-PARTY-NOTICES.txt` state both facts.
- The packages ship the MIT text as `MIT-AnyPlay.txt` beside the GPL text.
- A libmpv build with `-Dgpl=false` is a trial only. The owner decides about a switch.

## Owns

- `LICENSE`, the license field of `Cargo.toml`, `packaging/licenses`, `NOTICE_FILES` in `xtask/src/package.rs`

## Acceptance tests

- `license_texts_agree_with_the_package`
