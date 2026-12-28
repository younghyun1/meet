//! Chooses the command to run.

use meet_engine::Installation;

use super::{record, transcribe};
use crate::args::{Args, Command};
use crate::error::MeetError;
use crate::session;

/// Runs the requested command.
pub fn run(args: Args) -> Result<(), MeetError> {
    match args.command {
        None => match record::run(args.record) {
            Ok(directory) => transcribe::run(&directory, &args.transcribe),
            Err(error) => Err(error),
        },
        Some(Command::Record(options)) => match record::run(options) {
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        },
        Some(Command::Transcribe {
            path: Some(path),
            options,
            ..
        }) => transcribe::run(&path, &options),
        Some(Command::Transcribe {
            path: None,
            store,
            options,
        }) => match session::store(store.dir).and_then(|store| session::latest(&store)) {
            Ok(directory) => transcribe::run(&directory, &options),
            Err(error) => Err(error),
        },
        Some(Command::Last(store)) => {
            match session::store(store.dir).and_then(|store| session::latest(&store)) {
                Ok(directory) => {
                    let transcript = directory.join(session::TRANSCRIPT);
                    if !transcript.is_file() {
                        return Err(MeetError::NotTranscribed(directory));
                    }
                    println!("{}", transcript.display());
                    Ok(())
                }
                Err(error) => Err(error),
            }
        }
        Some(Command::Setup) => {
            let result = match Installation::locate() {
                Ok(install) => meet_engine::setup(&install, |step| eprintln!("==> {step}")),
                Err(error) => Err(error),
            };
            match result {
                Ok(()) => {
                    eprintln!("==> Ready");
                    Ok(())
                }
                Err(error) => Err(MeetError::Engine(error)),
            }
        }
    }
}
