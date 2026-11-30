//! Build script for `tuner-proto`.
//!
//! Enforces Agent-Native architectural constraints at compile time.

#[path = "../../build_linter.rs"]
mod build_linter;

fn main() {
    build_linter::run_linter();
}
