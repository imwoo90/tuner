//! Build script for `tuner-ui`.
//!
//! Enforces the Agent-Native architectural linter (`../../build_linter.rs`) across `src/`.

#[path = "../../build_linter.rs"]
mod build_linter;

fn main() {
    build_linter::run_linter();
}
