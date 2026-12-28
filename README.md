# meet

Records video calls on a Mac and transcribes them locally, with speaker labels. No audio leaves the machine; the network is used only to download the engine and models during setup.

`meet` works with any calling app because it records what the Mac plays, through ScreenCaptureKit, together with the microphone. The two tracks stay separate, so your own words are labelled "Me" and the other participants "Speaker 1", "Speaker 2" and so on.

```markdown
**Speaker 1** [00:18] Okay, that's fine. Am I supposed to be standing up there?

**Speaker 2** [00:25] So we've got both of these clipped on.

**Me** [01:00] Hello from my side. I think the remote control should cost $30 and ship in October.
```

Tell the other participants that you are recording. Many places require their consent.

## Requirements

- An Apple Silicon Mac with macOS 15 or later, and about 10 GB of free disk space
- Xcode, because the speech engine, [FluidAudio](https://github.com/FluidInference/FluidAudio), is written in Swift
- [rustup](https://rustup.rs), which installs the nightly Rust toolchain the build uses
- [fish](https://fishshell.com), for the shell functions; the `meet` program itself runs from any shell

## Install

```fish
git clone https://github.com/younghyun1/meet.git
source meet/fish/functions/meet-install.fish
meet-install
```

This builds the program for the local processor, installs it to `~/.local/bin`, symlinks the fish functions into your fish configuration, and runs `meet setup`. Setup builds a pinned release of the speech engine, downloads 5 GB of models and runs each model once so that macOS compiles it for your chip. Expect the first run to take several minutes besides the download. Keep the checkout, since the fish functions are links into it, and run `meet-install` again after pulling changes. The engine and models are stored in `~/.local/share/meet`.

The first recording needs two permissions, both granted to your terminal application under System Settings > Privacy & Security: **Screen & System Audio Recording**, and **Microphone**. Restart the terminal after granting them.

## Use

| Command | Effect |
|---|---|
| `meet` | Record until Ctrl-C, then transcribe |
| `meet-record --name standup` | Record only |
| `meet-transcribe` | Transcribe the latest recording |
| `meet-transcribe talk.m4a` | Transcribe any file that Core Audio can read, to `talk.transcript.md` beside it |
| `meet-last` | Open the latest transcript in `less` |

Recordings go to `~/Meetings/<date>_<time>_<name>/`, which holds `system.wav`, `mic.wav`, `transcript.md` and `transcript.json` (with word times). Set `MEET_DIR` to keep them elsewhere. An hour takes about 700 MB.

`meet` accepts the options of both steps, and `--help` lists them. For transcription, the default model is Parakeet Ultra, and the main options are:

- `--accurate` uses Cohere Transcribe 2.0 instead of Parakeet Ultra. It makes somewhat fewer errors and takes about three times as long.
- `--language ko` names the spoken language. It is **required for Arabic, Chinese, Japanese, Korean and Vietnamese**, which Parakeet does not know and would transcribe as nonsense; naming one of them selects Cohere. Set `MEET_LANGUAGE` to make a language the default.
- `--clean` leaves out fillers and false starts, and also selects Cohere.
- `--room` labels several people sharing the microphone "Room 1", "Room 2" and so on instead of "Me".

`MEET_LOG=info` logs the duration of each stage as JSON on stderr.

## Models

| Role | Model | Runs on | License |
|---|---|---|---|
| Speech, default | [Parakeet Ultra](https://huggingface.co/FluidInference/parakeet-ultra-coreml), 25 European languages | Neural Engine | CC BY 4.0 |
| Speech, `--accurate` | [Cohere Transcribe 2.0](https://huggingface.co/FluidInference/cohere-transcribe-2.0-coreml), 14 languages | Neural Engine, CPU | Apache 2.0 |
| Speakers | [Nemotron 3 Diarization](https://huggingface.co/FluidInference/nemotron-3-diarization-coreml), up to 8 voices per track | GPU | OpenMDW 1.1 |
| Echo cancellation | [LocalVQE](https://huggingface.co/FluidInference/localvqe-coreml) | CPU | Apache 2.0 |

[FluidAudio](https://github.com/FluidInference/FluidAudio) is the engine that runs all four. Cohere Transcribe covers Arabic, Chinese, Dutch, English, French, German, Greek, Italian, Japanese, Korean, Polish, Portuguese, Spanish and Vietnamese.

## Measurements

On an M4 Max (32-core GPU, 36 GB), using meeting ES2004a of the [AMI corpus](https://groups.inf.ed.ac.uk/ami/corpus/): 17.5 minutes, four speakers, mixed headset microphones. Word error rate ignores case, punctuation and fillers. One meeting is a small sample, so read the error rates as a rough ranking. Times cover transcription of a finished recording, including loading the models.

| | Word error rate | Time |
|---|---|---|
| `meet`, Parakeet Ultra | 15.9% | 5.0 s |
| `meet --accurate`, Cohere Transcribe 2.0 | 14.9% | 14.4 s |
| whisper.cpp 1.9.6, large-v3-turbo, default settings, no speaker labels | 23.3% | 35.5 s |

Recordings of calls also have a microphone track, which needs echo cancellation. With a synthetic one added to the same meeting (an echo of the meeting plus two spoken sentences), Parakeet took 16 s and Cohere 29 s.

## Layout

| Path | Contents |
|---|---|
| `crates/meet` | Command-line program |
| `crates/meet-capture` | Recording through ScreenCaptureKit |
| `crates/meet-engine` | Setup and the transcription pipeline |
| `crates/meet-transcript` | Speaker attribution and output formats |
| `crates/meet-audio` | WAV files |
| `fish/functions` | Shell functions |
| `docs/architecture` | [Design notes](docs/architecture/pipeline.md) |

## License

MIT for this repository. The engine and the models have their own licenses.
