//! `meet`: record a call and transcribe it without leaving this Mac.

mod args;
mod commands;
mod error;
mod logging;
mod session;

use std::process::ExitCode;

use clap::Parser;

use crate::args::Args;

// Background purging is left off: jemalloc does not support it on macOS.
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

fn main() -> ExitCode {
    logging::init();
    match commands::run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("meet: {error}");
            ExitCode::FAILURE
        }
    }
}
