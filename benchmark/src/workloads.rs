//! Additional CPU benchmark stages for the Unified HotCPU Benchmark Suite:
//! - Stage 2: Single-Core Burst (IPC + branch prediction + single-thread boost)
//! - Stage 3: AI Matrix Compute (multi-core blocked FP32 GEMM / SIMD throughput)
//! - Stage 4: Integer & Cache (multi-core LZ-style hash/compression + SHA-like mixing)

use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const STAGE_RAYTRACE_SECS: u64 = 8;
pub const STAGE_SINGLE_CORE_SECS: u64 = 4;
pub const STAGE_AI_MATRIX_SECS: u64 = 4;
pub const STAGE_INTEGER_CACHE_SECS: u64 = 4;
pub const TOTAL_SUITE_SECS: u64 =
    STAGE_RAYTRACE_SECS + STAGE_SINGLE_CORE_SECS + STAGE_AI_MATRIX_SECS + STAGE_INTEGER_CACHE_SECS;

/// Baseline ops per stage equivalent to 1.0k Apollo Moon Computers (1,000 × 1969 AGC).
pub const BASELINE_RAYTRACE_SAMPLES: f64 = 1_350_000.0;
pub const BASELINE_SINGLE_CORE_OPS: f64 = 4_000_000.0;
pub const BASELINE_AI_GFLOPS_OPS: f64 = 350_000_000.0;
pub const BASELINE_INTEGER_CACHE_OPS: f64 = 12_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchmarkStage {
    RayTrace,
    SingleCore,
    AiMatrix,
    IntegerCache,
}

impl BenchmarkStage {
    pub fn index(self) -> usize {
        match self {
            Self::RayTrace => 0,
            Self::SingleCore => 1,
            Self::AiMatrix => 2,
            Self::IntegerCache => 3,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::RayTrace => "3D Ray-Trace (Multi-Core)",
            Self::SingleCore => "Single-Core Burst (IPC)",
            Self::AiMatrix => "AI Matrix (SIMD / FP32)",
            Self::IntegerCache => "Integer & Cache (Hash/LZ)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::RayTrace => "1. Ray-Trace",
            Self::SingleCore => "2. Single-Core",
            Self::AiMatrix => "3. AI Matrix",
            Self::IntegerCache => "4. Int/Cache",
        }
    }

    pub fn duration_secs(self) -> u64 {
        match self {
            Self::RayTrace => STAGE_RAYTRACE_SECS,
            Self::SingleCore => STAGE_SINGLE_CORE_SECS,
            Self::AiMatrix => STAGE_AI_MATRIX_SECS,
            Self::IntegerCache => STAGE_INTEGER_CACHE_SECS,
        }
    }
}

/// Stage 2: Single-Core Burst — runs strictly on 1 thread to measure peak boost
/// clock, branch prediction, and scalar floating-point + integer IPC.
pub fn run_single_core_stage<F>(duration: Duration, mut on_progress: F) -> (u64, Duration)
where
    F: FnMut(f32, u64),
{
    let start = Instant::now();
    let deadline = start + duration;
    let mut ops: u64 = 0;

    // Deterministic pseudo-random state + small lookup table for branchy scalar work
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut acc_f: f64 = 1.0001;
    let mut table = [0u64; 1024];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = (i as u64).wrapping_mul(6364136223846793005).wrapping_add(1);
    }

    let mut last_report = Instant::now();
    while Instant::now() < deadline {
        // 4096 branchy mixed integer + FP operations per chunk
        for _ in 0..4096 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let idx = (state as usize) & 1023;
            let v = table[idx];
            if (state & 3) == 0 {
                acc_f = (acc_f * 1.0000013 + (v & 0xFF) as f64 * 0.0001).sin().abs() + 0.5;
            } else if (state & 3) == 1 {
                table[idx] = v.rotate_left(11) ^ state;
            } else {
                acc_f = (acc_f + 0.314159).sqrt();
                table[(idx + 7) & 1023] = v.wrapping_add(state.rotate_right(5));
            }
        }
        ops = ops.saturating_add(4096);
        std::hint::black_box((acc_f, state));

        if last_report.elapsed() >= Duration::from_millis(80) {
            let frac = (start.elapsed().as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
            on_progress(frac, ops);
            last_report = Instant::now();
        }
    }

    on_progress(1.0, ops);
    (ops, start.elapsed())
}

/// Stage 3: AI Matrix Compute — multi-threaded blocked FP32 matrix multiplication
/// (64×64 GEMM tiles) stressing SIMD / AVX2 / AVX-512 FMA pipelines.
pub fn run_ai_matrix_stage<F>(duration: Duration, mut on_progress: F) -> (u64, Duration)
where
    F: FnMut(f32, u64),
{
    let start = Instant::now();
    let deadline = start + duration;
    let stop = Arc::new(AtomicBool::new(false));
    let total_flops = Arc::new(AtomicU64::new(0));

    let threads = rayon::current_num_threads().max(1);
    let stop_bg = Arc::clone(&stop);
    let flops_bg = Arc::clone(&total_flops);

    let worker = std::thread::spawn(move || {
        (0..threads).into_par_iter().for_each(|tid| {
            const N: usize = 64;
            let mut a = vec![0.0f32; N * N];
            let mut b = vec![0.0f32; N * N];
            let mut c = vec![0.0f32; N * N];

            for i in 0..(N * N) {
                a[i] = ((i + tid * 17) % 97) as f32 * 0.011;
                b[i] = ((i * 3 + tid * 13) % 89) as f32 * 0.013;
            }

            let flops_per_gemm = (2 * N * N * N) as u64; // 524,288 FLOPs per 64x64 GEMM
            while !stop_bg.load(Ordering::Relaxed) && Instant::now() < deadline {
                // ikj loop order for clean auto-vectorization (AVX2/AVX-512 FMA)
                for i in 0..N {
                    let a_row = &a[i * N..(i + 1) * N];
                    let c_row = &mut c[i * N..(i + 1) * N];
                    for k in 0..N {
                        let aik = a_row[k];
                        let b_row = &b[k * N..(k + 1) * N];
                        for j in 0..N {
                            c_row[j] += aik * b_row[j];
                        }
                    }
                }
                std::hint::black_box(&c);
                // Prevent float overflow across iterations
                c[0] *= 0.001;
                flops_bg.fetch_add(flops_per_gemm, Ordering::Relaxed);
            }
        });
    });

    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(75));
        let frac = (start.elapsed().as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
        on_progress(frac, total_flops.load(Ordering::Relaxed));
    }

    stop.store(true, Ordering::Relaxed);
    let _ = worker.join();
    let final_flops = total_flops.load(Ordering::Relaxed);
    on_progress(1.0, final_flops);
    (final_flops, start.elapsed())
}

/// Stage 4: Integer & Cache — multi-threaded L2/L3 cache-sensitive dictionary
/// compression + SHA-style 32-bit mixing workload.
pub fn run_integer_cache_stage<F>(duration: Duration, mut on_progress: F) -> (u64, Duration)
where
    F: FnMut(f32, u64),
{
    let start = Instant::now();
    let deadline = start + duration;
    let stop = Arc::new(AtomicBool::new(false));
    let total_ops = Arc::new(AtomicU64::new(0));

    let threads = rayon::current_num_threads().max(1);
    let stop_bg = Arc::clone(&stop);
    let ops_bg = Arc::clone(&total_ops);

    let worker = std::thread::spawn(move || {
        (0..threads).into_par_iter().for_each(|tid| {
            // 256 KB per thread stresses L2/L3 cache hierarchy
            const BUF_LEN: usize = 256 * 1024;
            let mut src = vec![0u8; BUF_LEN];
            for (i, byte) in src.iter_mut().enumerate() {
                *byte = ((i.wrapping_mul(31) ^ (i >> 4) ^ tid) & 0xFF) as u8;
            }
            let mut hash_table = vec![0u32; 16_384];
            let mut digest: u32 = 0x6A09_E667 ^ (tid as u32);

            while !stop_bg.load(Ordering::Relaxed) && Instant::now() < deadline {
                let mut matches: u64 = 0;
                // LZ4-style 4-byte sliding window hash lookup + bit mixing
                let mut i = 0;
                while i + 4 < BUF_LEN {
                    let word = u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]]);
                    let h = ((word.wrapping_mul(2654435761)) >> 18) as usize & 16_383;
                    let prev = hash_table[h] as usize;
                    hash_table[h] = i as u32;
                    if prev < i && prev + 4 < BUF_LEN && src[prev] == src[i] && src[prev + 1] == src[i + 1] {
                        matches += 1;
                    }
                    // SHA-256-like integer mixing round
                    digest = digest.rotate_right(7) ^ word.wrapping_mul(0x85EB_CA6B);
                    digest = digest.wrapping_add(digest.rotate_left(13));
                    i += 4;
                }
                std::hint::black_box((digest, matches));
                // Count 4-byte blocks processed (65,535 per pass)
                ops_bg.fetch_add((BUF_LEN / 4) as u64, Ordering::Relaxed);
            }
        });
    });

    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(75));
        let frac = (start.elapsed().as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
        on_progress(frac, total_ops.load(Ordering::Relaxed));
    }

    stop.store(true, Ordering::Relaxed);
    let _ = worker.join();
    let final_ops = total_ops.load(Ordering::Relaxed);
    on_progress(1.0, final_ops);
    (final_ops, start.elapsed())
}
