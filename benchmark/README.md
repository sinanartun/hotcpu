# HotCPU Benchmark (Rust)

Multi-threaded CPU ray-tracing benchmark used by HotCPU for local scoring and (later) remote leaderboard uploads.

## Build

```bash
cd benchmark
cargo build --release
```

Binary: `target/release/hotcpu-benchmark.exe`

HotCPU copies this into its output folder as `benchmark/hotcpu-benchmark.exe` when present.

## Run

```bash
# GUI
cargo run --release

# Headless (JSON on stdout + file)
cargo run --release -- --headless --output %LOCALAPPDATA%\HotCPU\benchmark-last-result.json

# With upload (when your remote site is ready)
cargo run --release -- --auto-start --upload-url https://example.com/api/benchmarks --display-name "Alice"
```

## Score (v3) — Raspberry Power

The race runs for a **fixed 15 seconds**. Score is **relative to one Raspberry Pi 5**:

```
score = your_ray_samples / raspberry_pi5_baseline_samples
```

| Value | Meaning |
|-------|---------|
| **1.0** | Same throughput as one **Raspberry Pi 5** |
| **12.5** | About **12.5×** a Raspberry Pi 5 |
| **76** | High-end desktop (roughly) |

- Baseline constant: `RASPBERRY_PI5_SAMPLES_15S` in `src/result.rs` (ray samples a Pi 5 is expected to finish in 15s of this exact scene)
- Image: **800×600**, **10 samples/pixel**, multi-threaded tiles (Rayon)
- Kind: `cpu-raytrace-mt-v3` / `schemaVersion: 3`

## Result JSON

Written to `%LOCALAPPDATA%\HotCPU\benchmark-last-result.json` by default:

| Field | Description |
|-------|-------------|
| `schemaVersion` | `3` |
| `benchmarkKind` | `cpu-raytrace-mt-v3` |
| `score` | Floating score (`1.0` = one Raspberry Pi 5) |
| `scoreUnit` | `RPi5` |
| `baselineDevice` | `Raspberry Pi 5` |
| `baselineSamples` | Samples used for the Pi 5 baseline |
| `durationMs` | Wall-clock time (≈ 15 000) |
| `targetDurationSecs` | `15` |
| `pixels` / `samples` | Work completed during the window |
| `cpuName`, `logicalProcessors`, `physicalCores`, `totalMemoryMb` | System info |
| `displayName` | Optional public name |
| `machineIdHash` | Non-serial fingerprint for de-dupe |
| `startedAtUtc` / `finishedAtUtc` | ISO-ish UTC timestamps |

## Upload API (for your remote site)

`POST` to the configured URL with `Content-Type: application/json` and the result body above.

- **2xx** → treated as success  
- Anything else → shown as failure in the UI  

Leave the upload URL empty in HotCPU Settings until the site is ready; users can still race and save results locally.

## CLI flags

| Flag | Meaning |
|------|---------|
| `--headless` | No UI; print JSON and exit |
| `--auto-start` | Start race immediately (GUI) |
| `--auto-upload` | Upload when finished |
| `--auto-close` | Close GUI after finish |
| `--upload-url <URL>` | Leaderboard endpoint |
| `--display-name <NAME>` | Optional name |
| `--output <PATH>` | Results file path |
| `--app-version <VER>` | Embedded HotCPU version |

Env alternatives: `HOTCPU_BENCHMARK_UPLOAD_URL`, `HOTCPU_BENCHMARK_DISPLAY_NAME`, `HOTCPU_BENCHMARK_OUTPUT`, `HOTCPU_APP_VERSION`.
