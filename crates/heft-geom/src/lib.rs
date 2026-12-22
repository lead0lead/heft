//! The geometry behind heft's map: hyperbolic projection and gestures, the
//! layout of a scanned tree as cells in the hyperbolic plane, and what kind
//! of data fills each cell.

pub mod category;
pub mod hyper;
#[cfg(target_os = "macos")]
mod mac;
pub mod map;

pub use category::{Breakdown, Category};
pub use hyper::{Camera, Disk, ORIGIN, Polar};
pub use map::{Edit, Entry, Map, Settings};
