//! The LUT in a new core, as the next open after LOAD makes it.

mod common;

use anyplay_player::{Core, Options, lut};
use common::*;

#[test]
#[ignore = "long"]
fn a_core_starts_with_the_lut() {
    let _g = serial();
    let path = identity_cube("start");
    let mut options = Options::null();
    options.extra = lut::options(Some(&path))
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    let core = Core::create(&options).unwrap();
    let vf = core.property_string("vf").unwrap_or_default();
    assert!(vf.contains("@lut:"), "{vf}");
    // The running core can still take it off.
    lut::apply(&core, None).unwrap();
    assert_eq!(core.property_string("vf").as_deref(), Some(""));
    core.destroy().unwrap();
    let _ = std::fs::remove_file(&path);
}
