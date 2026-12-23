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

## Score (v5): Apollo Power

A multi-core 3D ray-trace runs for a **fixed 30 seconds** on every CPU thread:

```
score = your_ray_samples / APOLLO_KILO_SAMPLES
```

`1.0` = 1,000 Apollo Guidance Computers (1969), shown as `1k`.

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
| `--theme <PALETTE>` | Window colors; HotCPU passes its selected theme |

Env alternatives: `HOTCPU_BENCHMARK_UPLOAD_URL`, `HOTCPU_BENCHMARK_DISPLAY_NAME`, `HOTCPU_BENCHMARK_OUTPUT`, `HOTCPU_APP_VERSION`.
