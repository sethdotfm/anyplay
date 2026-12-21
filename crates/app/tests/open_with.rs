//! The Open With list of the packaging against the formats AnyPlay opens (ADR 0014).

use anyplay_app::open_with;

fn packaging_list() -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/open-with.txt");
    let text = std::fs::read_to_string(path).expect("packaging/open-with.txt");
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn open_with_list_matches_the_open_dialog() {
    let want: Vec<String> = open_with::extensions()
        .iter()
        .map(|e| e.to_string())
        .collect();
    let have = packaging_list();
    if std::env::var_os("ANYPLAY_PRINT_OPEN_WITH").is_some() {
        println!("{}", want.join("\n"));
    }
    let missing: Vec<_> = want.iter().filter(|e| !have.contains(e)).collect();
    let extra: Vec<_> = have.iter().filter(|e| !want.contains(e)).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "packaging/open-with.txt is out of step with the open dialog: missing {missing:?}, extra {extra:?}"
    );
    let mut sorted = have.clone();
    sorted.dedup();
    assert_eq!(sorted.len(), have.len(), "a repeated extension");
}
