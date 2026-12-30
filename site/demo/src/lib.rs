//! The AnyPlay interface in a browser, with synthetic data. `Demo` stands in for `crates/app`:
//! it builds the view model that the real `Shell` draws and answers the actions it returns.

pub mod audio;
pub mod demo;
pub mod facts;
#[path = "../../../crates/app/src/keys.rs"]
#[allow(dead_code)]
mod keys;
pub mod picture;
pub mod transport;
#[cfg(target_arch = "wasm32")]
mod web;
