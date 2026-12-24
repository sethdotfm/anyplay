//! HELP finds the bundled documentation and gives the browser a `file:` address, so it needs no
//! network.

use anyplay_app::help;
use std::path::{Path, PathBuf};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anyplay-help-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn page(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "<h1>AnyPlay</h1>").unwrap();
}

#[test]
fn help_opens_the_copy_in_the_mac_bundle() {
    let root = temp("mac");
    let want = root.join("AnyPlay.app/Contents/Resources/docs/index.html");
    page(&want);
    let exe = root.join("AnyPlay.app/Contents/MacOS/anyplay");
    assert_eq!(help::index(&exe), Some(want));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn help_opens_the_copy_in_the_windows_folder() {
    let root = temp("windows");
    let want = root.join("docs").join("index.html");
    page(&want);
    assert_eq!(help::index(&root.join("AnyPlay.exe")), Some(want));
    std::fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
#[test]
fn help_address_is_a_file_with_escaped_characters() {
    assert_eq!(
        help::file_url(Path::new("/Volumes/My #1 drive/docs/index.html")).unwrap(),
        "file:///Volumes/My%20%231%20drive/docs/index.html"
    );
}

#[cfg(windows)]
#[test]
fn help_address_keeps_the_drive_and_the_share() {
    assert_eq!(
        help::file_url(Path::new(r"C:\My apps\AnyPlay\docs\index.html")).unwrap(),
        "file:///C:/My%20apps/AnyPlay/docs/index.html"
    );
    assert_eq!(
        help::file_url(Path::new(r"\\server\share\docs\index.html")).unwrap(),
        "file://server/share/docs/index.html"
    );
}
