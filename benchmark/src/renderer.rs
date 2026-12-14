use crate::result::{
    round_score, SubScores, IMAGE_HEIGHT, IMAGE_WIDTH, SAMPLES_PER_PIXEL,
};
use crate::scene::{HitRecord, Material, Ray, Scene, Vec3};
use crate::workloads::{
    run_ai_matrix_stage, run_integer_cache_stage, run_single_core_stage, BenchmarkStage,
    BASELINE_AI_GFLOPS_OPS, BASELINE_INTEGER_CACHE_OPS, BASELINE_RAYTRACE_SAMPLES,
    BASELINE_SINGLE_CORE_OPS, STAGE_AI_MATRIX_SECS, STAGE_INTEGER_CACHE_SECS,
    STAGE_RAYTRACE_SECS, STAGE_SINGLE_CORE_SECS,
};

use rand::seq::SliceRandom;
use rand::Rng;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_DEPTH: i32 = 10;
const TILE_SIZE: u32 = 32;

fn checker_albedo(even: Vec3, odd: Vec3, scale: f64, p: Vec3) -> Vec3 {
    let s = if scale.abs() < 1e-9 { 1.0 } else { scale };
    let x = (p.x * s).floor() as i64;
    let z = (p.z * s).floor() as i64;
    if (x + z).rem_euclid(2) == 0 {
        even
    } else {
        odd
    }
}

fn schlick(cosine: f64, ref_idx: f64) -> f64 {
    let mut r0 = (1.0 - ref_idx) / (1.0 + ref_idx);
    r0 = r0 * r0;
    r0 + (1.0 - r0) * (1.0 - cosine).powi(5)
}

/// Deep cosmic dusk sky with a subtle warm amber horizon glow and starlight zenith.
fn sky_color(direction: Vec3, elapsed_secs: f64) -> Vec3 {
    let unit = direction.unit_vector();
    let t = (0.5 * (unit.y + 1.0)).clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);

    // Subtle hue shift along the horizon over the 15-second race
    let shift = 0.5 + 0.5 * (elapsed_secs * 0.45).sin();
    let horizon = Vec3::new(
        0.95 * (1.0 - shift * 0.35) + 0.25 * shift,
        0.48 * (1.0 - shift * 0.2) + 0.52 * shift,
        0.30 * (1.0 - shift * 0.2) + 0.78 * shift,
    );
    let mid = Vec3::new(0.16, 0.22, 0.44);
    let zenith = Vec3::new(0.04, 0.06, 0.14);

    if smooth < 0.45 {
        let u = smooth / 0.45;
        horizon * (1.0 - u) + mid * u
    } else {
        let u = (smooth - 0.45) / 0.55;
        mid * (1.0 - u) + zenith * u
    }
}

fn scatter(
    mat: Material,
    r_in: &Ray,
    rec: &HitRecord,
    rng: &mut impl Rng,
) -> Option<(Ray, Vec3)> {
    match mat {
        Material::Lambertian { albedo } => {
            let mut scatter_dir = rec.normal + Vec3::random_unit_vector(rng);
            if scatter_dir.near_zero() {
                scatter_dir = rec.normal;
            }
            Some((Ray::new(rec.p, scatter_dir), albedo))
        }
        Material::GlossyGrid {
            even,
            odd,
            scale,
            fuzz,
        } => {
            let albedo = checker_albedo(even, odd, scale, rec.p);
            // 55% glossy reflection, 45% soft diffuse bounce for rich obsidian studio floor
            if rng.random::<f64>() < 0.55 {
                let reflected = Vec3::reflect(r_in.direction.unit_vector(), rec.normal);
                let scattered = Ray::new(
                    rec.p,
                    reflected + Vec3::random_unit_vector(rng) * fuzz.clamp(0.0, 1.0),
                );
                if Vec3::dot(&scattered.direction, &rec.normal) > 0.0 {
                    Some((scattered, albedo * 1.15))
                } else {
                    None
                }
            } else {
                let mut scatter_dir = rec.normal + Vec3::random_unit_vector(rng);
                if scatter_dir.near_zero() {
                    scatter_dir = rec.normal;
                }
                Some((Ray::new(rec.p, scatter_dir), albedo))
            }
        }
        Material::Metal { albedo, fuzz } => {
            let reflected = Vec3::reflect(r_in.direction.unit_vector(), rec.normal);
            let scattered = Ray::new(
                rec.p,
                reflected + Vec3::random_unit_vector(rng) * fuzz.clamp(0.0, 1.0),
            );
            if Vec3::dot(&scattered.direction, &rec.normal) > 0.0 {
                Some((scattered, albedo))
            } else {
                None
            }
        }
        Material::Dielectric { ir } => {
            let attenuation = Vec3::ones();
            let refraction_ratio = if rec.front_face { 1.0 / ir } else { ir };

            let unit_dir = r_in.direction.unit_vector();
            let cos_theta = Vec3::dot(&(-unit_dir), &rec.normal).min(1.0);
            let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();

            let cannot_refract = refraction_ratio * sin_theta > 1.0;
            let direction =
                if cannot_refract || schlick(cos_theta, refraction_ratio) > rng.random::<f64>() {
                    Vec3::reflect(unit_dir, rec.normal)
                } else {
                    Vec3::refract(unit_dir, rec.normal, refraction_ratio)
                };

            Some((Ray::new(rec.p, direction), attenuation))
        }
        Material::DiffuseLight { .. } => None,
    }
}

fn ray_color(r: &Ray, scene: &Scene, depth: i32, elapsed_secs: f64, rng: &mut impl Rng) -> Vec3 {
    if depth <= 0 {
        return Vec3::zero();
    }

    if let Some(rec) = scene.hit(r, 0.001, f64::INFINITY) {
        if let Material::DiffuseLight { emit } = rec.material {
            return emit;
        }

        if let Some((scattered, attenuation)) = scatter(rec.material, r, &rec, rng) {
            return attenuation * ray_color(&scattered, scene, depth - 1, elapsed_secs, rng);
        }
        return Vec3::zero();
    }

    sky_color(r.direction, elapsed_secs)
}

/// ACES-inspired filmic tone map + gamma 2.0 so glowing orbs look punchy without clipping.
fn to_srgb_byte(c: f64) -> u8 {
    let x = c.max(0.0);
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let gamma = mapped.clamp(0.0, 1.0).sqrt();
    (255.999 * gamma) as u8
}

pub struct Camera {
    pub origin: Vec3,
    pub lower_left_corner: Vec3,
    pub horizontal: Vec3,
    pub vertical: Vec3,
}

impl Camera {
    pub fn orbit(elapsed_secs: f64) -> Self {
        // Smooth cinematic 360-degree camera orbit around the studio showcase.
        let orbit_angle = 0.55 + elapsed_secs * 0.42;
        let radius = 12.2;
        let height = 3.9 + 0.55 * (elapsed_secs * 0.6).sin();
        let lookfrom = Vec3::new(
            radius * orbit_angle.cos(),
            height,
            radius * orbit_angle.sin(),
        );
        let lookat = Vec3::new(0.0, 1.25, 0.0);
        let vup = Vec3::new(0.0, 1.0, 0.0);
        let vfov = 34.0_f64;
        let aspect_ratio = IMAGE_WIDTH as f64 / IMAGE_HEIGHT as f64;

        let theta = vfov.to_radians();
        let h = (theta / 2.0).tan();
        let viewport_height = 2.0 * h;
        let viewport_width = aspect_ratio * viewport_height;

        let w = (lookfrom - lookat).unit_vector();
        let u = Vec3::cross(&vup, &w).unit_vector();
        let v = Vec3::cross(&w, &u);

        let origin = lookfrom;
        let horizontal = u * viewport_width;
        let vertical = v * viewport_height;
        let lower_left_corner = origin - horizontal / 2.0 - vertical / 2.0 - w;

        Self {
            origin,
            lower_left_corner,
            horizontal,
            vertical,
        }
    }

    pub fn get_ray(&self, s: f64, t: f64) -> Ray {
        Ray::new(
            self.origin,
            self.lower_left_corner + self.horizontal * s + self.vertical * t - self.origin,
        )
    }
}

pub enum RenderMessage {
    StageStarted {
        stage: BenchmarkStage,
    },
    StageProgress {
        stage: BenchmarkStage,
        fraction: f32,
        ops: u64,
    },
    StageCompleted {
        stage: BenchmarkStage,
        score: f64,
    },
    Tile {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        data: Vec<u8>,
    },
    /// Emitted whenever a full animated 3D frame completes during Stage 1.
    FrameCompleted {
        frame_index: u32,
    },
    /// Unified 4-stage suite finished.
    Done {
        duration: Duration,
        pixels_rendered: u64,
        samples_rendered: u64,
        sub_scores: SubScores,
    },
}

/// Run the unified 4-stage CPU benchmark suite:
/// 1. 3D Ray-Trace (Multi-Core FP, 8s)
/// 2. Single-Core Burst (IPC & Boost, 4s)
/// 3. AI Matrix Compute (SIMD / FP32 GEMM, 4s)
/// 4. Integer & Cache (LZ Hash + SHA Mixing, 4s)
pub fn render(tx: Sender<RenderMessage>, _initial_scene: &Scene) {
    let suite_start = Instant::now();

    // --- Stage 1: Multi-Core 3D Ray-Trace ---
    let _ = tx.send(RenderMessage::StageStarted {
        stage: BenchmarkStage::RayTrace,
    });
    let ray_start = Instant::now();
    let ray_deadline = ray_start + Duration::from_secs(STAGE_RAYTRACE_SECS);
    let stop = Arc::new(AtomicBool::new(false));
    let pixels_total = Arc::new(AtomicU64::new(0));

    let mut base_tiles = Vec::new();
    for y in (0..IMAGE_HEIGHT).step_by(TILE_SIZE as usize) {
        for x in (0..IMAGE_WIDTH).step_by(TILE_SIZE as usize) {
            base_tiles.push((x, y));
        }
    }

    let mut frame_index: u32 = 0;

    while Instant::now() < ray_deadline && !stop.load(Ordering::Relaxed) {
        let elapsed_secs = ray_start.elapsed().as_secs_f64();
        let frame_scene = Scene::for_time(elapsed_secs);
        let camera = Camera::orbit(elapsed_secs);

        let mut tiles = base_tiles.clone();
        let mut rng = rand::rng();
        tiles.shuffle(&mut rng);

        let stop_flag = Arc::clone(&stop);
        let pixels_counter = Arc::clone(&pixels_total);
        let tx_tiles = tx.clone();

        tiles.into_par_iter().for_each(|(tile_x, tile_y)| {
            if Instant::now() >= ray_deadline || stop_flag.load(Ordering::Relaxed) {
                return;
            }

            let tile_w = std::cmp::min(TILE_SIZE, IMAGE_WIDTH - tile_x);
            let tile_h = std::cmp::min(TILE_SIZE, IMAGE_HEIGHT - tile_y);
            let mut tile_data = Vec::with_capacity((tile_w * tile_h * 3) as usize);
            let mut rng = rand::rng();

            for y_offset in 0..tile_h {
                let y_coord = tile_y + y_offset;
                let y_inverted = IMAGE_HEIGHT - 1 - y_coord;

                for x_offset in 0..tile_w {
                    let x_coord = tile_x + x_offset;

                    let mut pixel_color = Vec3::zero();
                    for _ in 0..SAMPLES_PER_PIXEL {
                        let s = (x_coord as f64 + rng.random::<f64>()) / (IMAGE_WIDTH - 1) as f64;
                        let t =
                            (y_inverted as f64 + rng.random::<f64>()) / (IMAGE_HEIGHT - 1) as f64;

                        let r = camera.get_ray(s, t);
                        pixel_color = pixel_color
                            + ray_color(&r, &frame_scene, MAX_DEPTH, elapsed_secs, &mut rng);
                    }

                    let scale = 1.0 / SAMPLES_PER_PIXEL as f64;
                    tile_data.push(to_srgb_byte(pixel_color.x * scale));
                    tile_data.push(to_srgb_byte(pixel_color.y * scale));
                    tile_data.push(to_srgb_byte(pixel_color.z * scale));
                }
            }

            let px = (tile_w * tile_h) as u64;
            pixels_counter.fetch_add(px, Ordering::Relaxed);

            let _ = tx_tiles.send(RenderMessage::Tile {
                x: tile_x,
                y: tile_y,
                width: tile_w,
                height: tile_h,
                data: tile_data,
            });
        });

        frame_index = frame_index.saturating_add(1);
        let _ = tx.send(RenderMessage::FrameCompleted { frame_index });
    }

    stop.store(true, Ordering::Relaxed);
    let pixels_rendered = pixels_total.load(Ordering::Relaxed);
    let samples_rendered = pixels_rendered * SAMPLES_PER_PIXEL as u64;
    let raytrace_score = round_score(samples_rendered as f64 / BASELINE_RAYTRACE_SAMPLES);
    let _ = tx.send(RenderMessage::StageCompleted {
        stage: BenchmarkStage::RayTrace,
        score: raytrace_score,
    });

    // --- Stage 2: Single-Core Burst ---
    let _ = tx.send(RenderMessage::StageStarted {
        stage: BenchmarkStage::SingleCore,
    });
    let (sc_ops, _) = run_single_core_stage(Duration::from_secs(STAGE_SINGLE_CORE_SECS), |frac, ops| {
        let _ = tx.send(RenderMessage::StageProgress {
            stage: BenchmarkStage::SingleCore,
            fraction: frac,
            ops,
        });
    });
    let single_core_score = round_score(sc_ops as f64 / BASELINE_SINGLE_CORE_OPS);
    let _ = tx.send(RenderMessage::StageCompleted {
        stage: BenchmarkStage::SingleCore,
        score: single_core_score,
    });

    // --- Stage 3: AI Matrix Compute (FP32 GEMM) ---
    let _ = tx.send(RenderMessage::StageStarted {
        stage: BenchmarkStage::AiMatrix,
    });
    let (ai_flops, _) = run_ai_matrix_stage(Duration::from_secs(STAGE_AI_MATRIX_SECS), |frac, ops| {
        let _ = tx.send(RenderMessage::StageProgress {
            stage: BenchmarkStage::AiMatrix,
            fraction: frac,
            ops,
        });
    });
    let ai_matrix_score = round_score(ai_flops as f64 / BASELINE_AI_GFLOPS_OPS);
    let _ = tx.send(RenderMessage::StageCompleted {
        stage: BenchmarkStage::AiMatrix,
        score: ai_matrix_score,
    });

    // --- Stage 4: Integer & Cache ---
    let _ = tx.send(RenderMessage::StageStarted {
        stage: BenchmarkStage::IntegerCache,
    });
    let (int_ops, _) = run_integer_cache_stage(Duration::from_secs(STAGE_INTEGER_CACHE_SECS), |frac, ops| {
        let _ = tx.send(RenderMessage::StageProgress {
            stage: BenchmarkStage::IntegerCache,
            fraction: frac,
            ops,
        });
    });
    let integer_cache_score = round_score(int_ops as f64 / BASELINE_INTEGER_CACHE_OPS);
    let _ = tx.send(RenderMessage::StageCompleted {
        stage: BenchmarkStage::IntegerCache,
        score: integer_cache_score,
    });

    let sub_scores = SubScores {
        raytrace: raytrace_score,
        single_core: single_core_score,
        ai_matrix: ai_matrix_score,
        integer_cache: integer_cache_score,
    };

    let _ = tx.send(RenderMessage::Done {
        duration: suite_start.elapsed(),
        pixels_rendered,
        samples_rendered,
        sub_scores,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Sphere;

    #[test]
    fn center_sphere_projects_with_circular_aspect_ratio() {
        let cam = Camera::orbit(0.0);
        let mut test_scene = Scene::new();
        test_scene.add(Box::new(Sphere {
            center: Vec3::new(0.0, 1.25, 0.0),
            radius: 1.5,
            material: Material::Lambertian { albedo: Vec3::ones() },
        }));

        let (mut min_x, mut max_x, mut min_y, mut max_y) = (IMAGE_WIDTH, 0, IMAGE_HEIGHT, 0);
        for y in 0..IMAGE_HEIGHT {
            let t = (IMAGE_HEIGHT - 1 - y) as f64 / (IMAGE_HEIGHT - 1) as f64;
            for x in 0..IMAGE_WIDTH {
                let s = x as f64 / (IMAGE_WIDTH - 1) as f64;
                if test_scene.hit(&cam.get_ray(s, t), 0.001, f64::INFINITY).is_some() {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }

        let w = (max_x - min_x) as f64;
        let h = (max_y - min_y) as f64;
        let ratio = w / h;
        assert!(
            (ratio - 1.0).abs() < 0.05,
            "Sphere should project as a circle (w={w}, h={h}, ratio={ratio:.3})"
        );
    }
}
