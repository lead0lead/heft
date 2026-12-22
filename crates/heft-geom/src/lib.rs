//! The geometry behind heft's map: hyperbolic projection and gestures, the
//! layout of a scanned tree as cells in the hyperbolic plane, where their
//! names go, and what kind of data fills each cell.

pub mod category;
pub mod hyper;
pub mod label;
#[cfg(target_os = "macos")]
mod mac;
pub mod map;

pub use category::{Breakdown, Category};
pub use hyper::{Camera, Disk, ORIGIN, Polar};
pub use label::Label;
pub use map::{Edit, Entry, Map, Settings};
