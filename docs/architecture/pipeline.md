# Pipeline design

[`meet`](../../README.md) records a call into two files, `system.wav` for what the Mac plays and `mic.wav` for the microphone, and turns them into one transcript with speaker labels. This page explains how, and why it is built this way.

## Recording

ScreenCaptureKit delivers system audio and the microphone as separate streams stamped by one clock. Each buffer is written at the position its timestamp gives, and gaps are filled with silence, so the two files stay aligned to within 50 ms regardless of how long the call lasts.

If macOS interrupts capture, for example because a monitor is unplugged, the recorder starts a new stream and continues in the same files. WAV headers are rewritten every five seconds, so a crash leaves playable files that lack at most the last few seconds.

System audio is captured at 48 kHz and the microphone at its own rate. If the microphone changes during a call, its audio is converted to the rate the file started with.

Audio that cannot be decoded ends the recording with an error and keeps what was recorded before it, so that a fault is not mistaken for silence.

## Transcription

```text
system.wav -> 16 kHz -+-> diarize (GPU) -----------------------+
                      | reference                              |
                      v                                        +-> pack -> recognize -> transcript
mic.wav ----> 16 kHz -> cancel echo (CPU) -> diarize (GPU) ----+
```

- **Echo cancellation** uses the system track as the reference. Without it, a call played over loudspeakers appears twice: once as the other participants and once as "Me". Long recordings are split into parts processed in parallel, each starting 10 s early. The canceller adapts during those 10 s, and their output is discarded.
- **Diarization** finds when each voice speaks. It runs on each track separately. The result decides which audio is recognized and, afterwards, who said each word.- **Packing** cuts the detected speech out of both tracks, with half a second around it, and places the pieces one after another in a single file. Word times are mapped back to the recording afterwards. A single file means that the recognizer is loaded once, and removing long silences matters because Cohere Transcribe drops sentences that follow them. The drawback of packing is that speech the diarizer misses is never transcribed.
- **Recognition** uses Parakeet Ultra on the Neural Engine by default. Cohere Transcribe runs its encoder on the Neural Engine and its decoder on the CPU, and works on six 35-second windows of audio at once.

The placement of Cohere Transcribe was chosen by measurement, on a 17.5-minute meeting and an M4 Max. Word error rates were between 14.5% and 14.6% in every case. The first row is what `meet` uses. Times are for recognition alone, without conversion and diarization.

| Encoder | Decoder | Windows at once | Time | Peak resident memory |
|---|---|---|---|---|
| Neural Engine | CPU | 6 | 13.3 s | 5.8 GB |
| Neural Engine | GPU | 6 | 14.5 s | 7.8 GB |
| Neural Engine | Neural Engine | 3 | 22.2 s | 5.0 GB |
| GPU | CPU | 4 | 24.6 s | 27.0 GB |
| Neural Engine | Neural Engine | 6 | 28.8 s | 5.5 GB |

## Engine

The models are published as Core ML packages with a Swift host, [FluidAudio](https://github.com/FluidInference/FluidAudio). `meet setup` builds FluidAudio's command-line program from a pinned commit, and `meet` calls that program as a subprocess. Cohere's files are pinned to a revision and checked against SHA-256 sums in `crates/meet-engine/models`. FluidAudio downloads the other models itself without pinning them, so those can change between installations.

## Conventions

- Errors are handled with `match` where they occur; `unwrap`, `expect` and `panic!` are denied by lint.
- Logs are JSON on stderr, since stdout carries results. They show warnings only unless `MEET_LOG` is set.
- Release builds use `target-cpu=native` and compile the standard library with the same flags, which requires nightly Rust. Binaries are therefore not portable to older chips.
