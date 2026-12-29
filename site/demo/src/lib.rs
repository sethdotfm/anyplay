//! The AnyPlay interface in a browser, with synthetic data. `Demo` stands in for `crates/app`:
//! it builds the view model that the real `Shell` draws and answers the actions it returns.

pub mod audio;
pub mod camera;
pub mod demo;
pub mod facts;
#[path = "../../../crates/app/src/keys.rs"]
#[allow(dead_code)]
mod keys;
#[path = "../../../crates/probe/src/lut.rs"]
#[allow(dead_code)]
mod lut;
pub mod picture;
pub mod transport;
pub mod view;
#[cfg(target_arch = "wasm32")]
mod web;
