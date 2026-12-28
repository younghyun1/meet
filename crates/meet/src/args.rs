//! Command-line arguments.

use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};

/// Record video calls and transcribe them on this Mac.
///
/// Without a command, records until Ctrl-C and then transcribes.
#[derive(Debug, Parser)]
#[command(version, args_conflicts_with_subcommands = true)]
pub struct Args {
    /// What to do.
    #[command(subcommand)]
    pub command: Option<Command>,
    #[command(flatten)]
    pub record: RecordArgs,
    #[command(flatten)]
    pub transcribe: TranscribeArgs,
}

/// Commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Record system audio and the microphone until Ctrl-C.
    Record(RecordArgs),
    /// Transcribe a recording, or any audio or video file.
    Transcribe {
        /// Recording directory or media file. Defaults to the latest recording.
        path: Option<PathBuf>,
        #[command(flatten)]
        store: StoreArgs,
        #[command(flatten)]
        options: TranscribeArgs,
    },
    /// Print the path of the latest transcript.
    Last(StoreArgs),
    /// Build the speech engine and download the models.
    Setup,
}

/// Where recordings are kept.
#[derive(Debug, Clone, clap::Args)]
pub struct StoreArgs {
    /// Directory of recordings [default: ~/Meetings].
    #[arg(long, env = "MEET_DIR", value_name = "DIR")]
    pub dir: Option<PathBuf>,
}

/// Recording options.
#[derive(Debug, Clone, clap::Args)]
pub struct RecordArgs {
    #[command(flatten)]
    pub store: StoreArgs,
    /// Name added to the recording's directory.
    #[arg(long, short)]
    pub name: Option<String>,
    /// Record system audio only.
    #[arg(long)]
    pub no_mic: bool,
    /// Stop by itself after this many minutes.
    #[arg(long, value_name = "MINUTES", value_parser = minutes)]
    pub limit: Option<Duration>,
}

/// Transcription options.
#[derive(Debug, Clone, clap::Args)]
pub struct TranscribeArgs {
    /// Speech model [default: parakeet, or cohere if another option needs it].
    #[arg(long, short, value_enum)]
    pub model: Option<ModelArg>,
    /// Shorthand for --model cohere: fewer errors, about three times the time.
    #[arg(long, short, conflicts_with = "model")]
    pub accurate: bool,
    /// Spoken language as a two-letter code, or auto. Languages that Parakeet lacks, such as
    /// ko, ja and zh, select Cohere; without this option they are not recognized.
    #[arg(long, short, env = "MEET_LANGUAGE", default_value = "auto", value_parser = language)]
    pub language: String,
    /// Leave out fillers and false starts. Selects Cohere.
    #[arg(long)]
    pub clean: bool,
    /// Several people share the microphone: label them separately instead of "Me".
    #[arg(long)]
    pub room: bool,
    /// Print the transcript as well as saving it.
    #[arg(long, short)]
    pub print: bool,
}

impl TranscribeArgs {
    /// Chooses the model: an explicit choice wins, then whatever the other options need.
    pub fn model(&self) -> ModelArg {
        /// Accepted languages that Parakeet does not know.
        const COHERE_ONLY: [&str; 5] = ["ar", "ja", "ko", "vi", "zh"];
        match self.model {
            Some(model) => model,
            None if self.accurate || self.clean || COHERE_ONLY.contains(&&*self.language) => {
                ModelArg::Cohere
            }
            None => ModelArg::Parakeet,
        }
    }
}

/// Selectable models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ModelArg {
    /// Cohere Transcribe 2.0: most accurate, 14 languages.
    Cohere,
    /// Parakeet Ultra: fastest, 25 European languages.
    Parakeet,
}

fn minutes(value: &str) -> Result<Duration, String> {
    match value.parse::<f64>() {
        Ok(minutes) if minutes > 0.0 && minutes <= 10_000.0 => {
            Ok(Duration::from_secs_f64(minutes * 60.0))
        }
        _ => Err("expected a positive number of minutes".to_owned()),
    }
}

/// Checked here because the engine reports an unknown language only after loading.
fn language(value: &str) -> Result<String, String> {
    const KNOWN: [&str; 15] = [
        "auto", "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
    ];
    if KNOWN.contains(&value) {
        Ok(value.to_owned())
    } else {
        Err(format!("expected one of {}", KNOWN.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory, Parser};

    use super::{Args, Command, ModelArg};

    #[test]
    fn definition_is_consistent() {
        Args::command().debug_assert();
    }

    #[test]
    fn accepts_options_with_and_without_a_command() {
        let args = Args::try_parse_from(["meet", "--name", "standup", "--accurate"]);
        assert!(matches!(args, Ok(a) if a.command.is_none() && a.transcribe.accurate));
        let args = Args::try_parse_from(["meet", "transcribe", "a.m4a", "-l", "ko"]);
        assert!(matches!(
            args,
            Ok(Args {
                command: Some(Command::Transcribe { .. }),
                ..
            })
        ));
    }

    #[test]
    fn options_choose_a_model_that_supports_them() {
        let model = |options: &[&str]| {
            let args = ["meet"].iter().chain(options);
            Args::try_parse_from(args)
                .ok()
                .map(|args| args.transcribe.model())
        };
        assert_eq!(model(&[]), Some(ModelArg::Parakeet));
        assert_eq!(model(&["-l", "de"]), Some(ModelArg::Parakeet));
        assert_eq!(model(&["-l", "ko"]), Some(ModelArg::Cohere));
        assert_eq!(model(&["--clean"]), Some(ModelArg::Cohere));
        assert_eq!(model(&["--accurate"]), Some(ModelArg::Cohere));
        assert_eq!(
            model(&["-l", "ko", "-m", "parakeet"]),
            Some(ModelArg::Parakeet)
        );
        assert_eq!(model(&["--accurate", "-m", "parakeet"]), None);
    }

    #[test]
    fn rejects_bad_values() {
        assert!(Args::try_parse_from(["meet", "record", "--limit", "-1"]).is_err());
        assert!(Args::try_parse_from(["meet", "record", "--limit", "NaN"]).is_err());
        assert!(Args::try_parse_from(["meet", "transcribe", "-l", "klingon"]).is_err());
    }
}
