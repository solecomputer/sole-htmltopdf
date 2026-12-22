#![forbid(unsafe_code)]

mod contracts;
mod core;
mod destination;
mod endpoints;
mod flags;
mod furniture;
mod host;
mod invocation;
mod scalars;

use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(core::run(std::env::args_os().skip(1)))
}
