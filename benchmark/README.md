# HotCPU Benchmark (Rust)

Multi-threaded CPU ray-tracing benchmark used by HotCPU for local scoring and optional leaderboard uploads.

## Build

```bash
cd benchmark
cargo build --release
```

Binary: `target/release/hotcpu-benchmark.exe`

HotCPU copies this into its output folder as `benchmark/hotcpu-benchmark.exe` when present.
`publish.ps1` and `publish_store.ps1` build it first and stop if that fails.

## Run

```bash
# GUI
cargo run --release

# Headless (JSON on stdout + file)
cargo run --release -- --headless --output %LOCALAPPDATA%\HotCPU\benchmark-last-result.json

# With upload
cargo run --release -- --auto-start --upload-url https://example.com/api/benchmarks --display-name "Alice"
```

## Score (v5): Apollo Power

A multi-core 3D ray-trace runs for a **fixed 30 seconds** on every CPU thread:

```
score = your_ray_samples / APOLLO_KILO_SAMPLES
```

`1.0` = 1,000 Apollo Guidance Computers (1969). People see the number of Apollo computers, so
`178.11` is shown as `178,110`; the stored and uploaded unit stays `kApollo`.

- Image: **800x600**, **10 samples/pixel**, multi-threaded rows (Rayon)
- Kind: `cpu-raytrace-mt-v5` / `schemaVersion: 5`
- Not comparable with the retired 4-stage suite (`cpu-unified-v4`)

## Result JSON

Written to `%LOCALAPPDATA%\HotCPU\benchmark-last-result.json` by default:

| Field | Description |
|-------|-------------|
| `schemaVersion` | `5` |
| `benchmarkKind` | `cpu-raytrace-mt-v5` |
| `score` | Floating score (`1.0` = 1,000 Apollo Guidance Computers) |
| `scoreUnit` | `kApollo` |
| `baselineDevice` | `Apollo Moon Computer` |
| `baselineSamples` | Samples that equal a score of `1.0` |
| `durationMs` | Wall-clock time (≈ 30 000) |
| `targetDurationSecs` | `30` |
| `pixels` / `samples` | Work completed during the window |
| `cpuName`, `logicalProcessors`, `physicalCores`, `totalMemoryMb` | System info |
| `displayName` | Optional public name |
| `machineIdHash` | One entry per PC: the `--machine-id` value from HotCPU (SHA-256 of CPU ID, board serial and system UUID), or a random ID when run on its own |
| `startedAtUtc` / `finishedAtUtc` | ISO-ish UTC timestamps |

## Upload API

`POST` to the configured URL with `Content-Type: application/json` and the body built by
`upload_body` in `src/upload.rs`. It has fewer fields than the result file: no operating system, CPU
clock or timestamps. The privacy policy (`website/privacy.html`) lists what is sent, so update
both together. The `hardware` object (motherboard, memory, disks, gpu, monitors, mouse, keyboard) comes from
HotCPU and is only sent from the window, after the user has seen it and left its box ticked. The server is in `leaderboard-worker/`; it only accepts the current benchmark kind.

- **2xx** → treated as success  
- Anything else → shown as failure in the UI  

Without `--upload-url` results are only saved locally.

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
| `--machine-id <ID>` | Leaderboard identity passed by HotCPU |
| `--thermals <PATH>` | Peak temperature and power of the last run, written by HotCPU and added to the upload |
| `--hardware <PATH>` | Hardware details written by HotCPU, shown in the window and added to the upload if the user agrees |
| `--app-version <VER>` | Embedded HotCPU version |
| `--theme <PALETTE>` | Window colors; HotCPU passes its selected theme |

Env alternatives: `HOTCPU_BENCHMARK_UPLOAD_URL`, `HOTCPU_BENCHMARK_DISPLAY_NAME`, `HOTCPU_BENCHMARK_OUTPUT`, `HOTCPU_APP_VERSION`.
