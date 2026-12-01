# Spike A — speech recognition from Rust

Step 2 of [REBUILD-META-PLAN.md](REBUILD-META-PLAN.md). Run 2026-11-28.

**Question:** can Rust run Parakeet v3 at the quality and speed we have now?

**Answer:** quality yes, speed and memory no. It works and gives the same words, but on this
Mac it is about 3× slower, uses 13–26× the memory, and runs on the processor instead of the
Neural Engine. The pass mark set beforehand was "within 2× of today" — missed.

## What was tested

- Rust library `parakeet-rs` 0.4.4 (ONNX Runtime underneath), model
  `istupakov/parakeet-tdt-0.6b-v3-onnx` from Hugging Face, in two sizes: compact (int8,
  670 MB) and full precision (2.55 GB).
- Baseline: today's `ears file … --model parakeet-v3` (FluidAudio, CoreML).
- Four recordings, 16–21 s each: three real English ones from FluidAudio's own test set, one
  Spanish made with the Mac's `say` voice (synthetic — clean speech, easier than a real voice).
- Each file transcribed twice; the second time is reported.

The Mac was under heavy load from other work during every run (load average 35–53), so the
absolute times are pessimistic. All three were measured back to back under the same load, so
the comparison between them holds.

## Results

| | FluidAudio (today) | Rust, compact model | Rust, full precision |
|---|---|---|---|
| Time for a ~20 s recording | 0.14–0.23 s | 0.44–0.68 s | 0.42–0.69 s |
| Times faster than real time | about 100× | 32–38× | 31–37× |
| Peak memory of the process | 0.1 GB | 1.4 GB | 2.8 GB |
| Model on disk | 0.48 GB | 0.67 GB | 2.55 GB |
| Loading the model | 0.3 s once cached; 16 s the first time | 1.0 s | 3.7 s |
| Runs on | Neural Engine | processor cores | processor cores |

FluidAudio's memory figure is its own process only; CoreML keeps part of the model outside
it, so the real gap is smaller than the table shows, though still large.

### Text

- **Full precision:** the same words as FluidAudio on all four recordings, English and
  Spanish. Only punctuation differs (it adds question marks FluidAudio leaves out).
- **Compact:** one wrong word in four recordings ("dev air environment" for "dev
  environment"), one British spelling ("analysing"), and extra sentence breaks.

### Other routes tried

- **Rust through CoreML** (ONNX Runtime's CoreML option): works but is slower than the plain
  processor route — 0.64–2.2 s per recording. The library's own notes call it unstable.
- **Pure Rust on the GPU** (the library's Metal backend): built, but refused this model
  export ("not supported by the burn backend"). It needs the library author's own export,
  another 2.5 GB download. Not tested.

## Which of today's eight models exist for Rust

| Model | For Rust |
|---|---|
| Parakeet v3 (default) | Yes — tested here |
| Parakeet Ultra | Listed by the library, same code path. Not run. |
| Parakeet v2 | Not listed by the library; exports exist elsewhere. Not run. |
| Parakeet Redux, 110M, Phonon 2.5, Bark 3.0, Bark 3.0 Clean | Not found |

## What this means for the rebuild

The condition was "go Rust if Rust keeps Parakeet-class models". It does keep v3 and Ultra,
and the words come out the same. What it costs on this Mac:

- about 3× the time per transcription — still far faster than real time, and fast enough for
  the live preview;
- over a gigabyte more memory while the model is loaded;
- processor cores instead of the Neural Engine, on a Mac that is often busy with a game or a
  stream — the exact situation where the Neural Engine is free and the processor is not;
- five of the eight models in the picker go away.

Since the rebuild is Mac only, portability buys nothing here. **Recommendation: keep
FluidAudio in the Swift shell, behind one small interface (audio in, text out), and let the
Rust core receive finished text.** The interface keeps the door open: the Rust route is
proven to work and can be swapped in later without touching the core.

## Decision

Taken 2026-11-28: **speech stays in Swift.** FluidAudio sits behind an audio-in, text-out
interface in the Swift shell; the Rust core receives finished text.

## Left on disk by this spike

All inside `spikes/` in the project, about 7 GB: Rust toolchain 1.1 GB, model files 3.0 GB,
build output 3.1 GB. Safe to delete as a whole once the decision is taken — except the
toolchain, which spikes B and C need.

> **Later:** the `spikes/` folder was deleted on 2026-11-28. Paths into it in this document no
> longer exist. The Rust toolchain moved to `tools/rust`; the check data is in `tests/data/`.
