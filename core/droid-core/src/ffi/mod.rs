//! What the Swift shell may call. Thin: every function here hands straight on to a plain
//! Rust crate, which is where the tests are. One file per subject; each becomes the
//! bindings of its own crate (docs/SPLIT-PLAN.md, step 4).

mod compose;
mod computers;
mod droid;
mod ears;
mod pair;
mod phones;
mod relay;
mod updates;

pub use compose::*;
pub use computers::*;
pub use droid::*;
pub use ears::*;
pub use pair::*;
pub use phones::*;
pub use relay::*;
pub use updates::*;

/// Name and version of the core, for the log line the app writes at start.
#[uniffi::export]
pub fn core_version() -> String {
    format!("droid-core {}", env!("CARGO_PKG_VERSION"))
}
