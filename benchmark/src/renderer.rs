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

use rand::Rng;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_DEPTH: i32 = 8;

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

/// Deep midnight cosmic studio backdrop with soft studio reflection bands and horizon glow.
fn sky_color(direction: Vec3, elapsed_secs: f64) -> Vec3 {
    let unit = direction.unit_vector();
    let elev = unit.y.clamp(0.0, 1.0);
    let smooth = elev.powf(0.65);

    let shift = 0.5 + 0.5 * (elapsed_secs * 0.40).sin();
    let horizon = Vec3::new(
        0.16 * (1.0 - shift * 0.35) + 0.06 * shift,
        0.11 * (1.0 - shift * 0.20) + 0.16 * shift,
        0.22 * (1.0 - shift * 0.15) + 0.30 * shift,
    );
    let mid = Vec3::new(0.045, 0.075, 0.165);
    let zenith = Vec3::new(0.014, 0.022, 0.055);

    let mut col = if smooth < 0.38 {
        let u = smooth / 0.38;
        horizon * (1.0 - u) + mid * u
    } else {
        let u = (smooth - 0.38) / 0.62;
        mid * (1.0 - u) + zenith * u
    };

    // Subtle overhead studio softbox strips for crisp chrome/glass reflections
    let key_dir = Vec3::new(0.55, 0.72, 0.42).unit_vector();
    let key_spec = Vec3::dot(&unit, &key_dir).max(0.0).powf(28.0);
    col = col + Vec3::new(1.15, 0.96, 0.78) * key_spec;

    let rim_dir = Vec3::new(-0.65, 0.52, -0.55).unit_vector();
    let rim_spec = Vec3::dot(&unit, &rim_dir).max(0.0).powf(20.0);
    col = col + Vec3::new(0.28, 0.72, 1.05) * rim_spec;

    col
}

fn clamp_hdr(c: Vec3, max_val: f64) -> Vec3 {
    Vec3::new(c.x.min(max_val), c.y.min(max_val), c.z.min(max_val))
}

/// Noise-free analytic direct illumination from studio key/rim lights and orbiting neon orbs,
/// with real ray-traced contact shadows for the key light.
fn shade_direct(
    rec: &HitRecord,
    view_dir: Vec3,
    albedo: Vec3,
    shininess: f64,
    spec_strength: f64,
    scene: &Scene,
) -> Vec3 {
    let mut sum = albedo * Vec3::new(0.10, 0.13, 0.20); // subtle studio ambient

    for light in &scene.lights {
        let to_light = light.position - rec.p;
        let dist2 = to_light.length_squared();
        let dist = dist2.sqrt();
        if dist < 1e-4 {
            continue;
        }
        let l_dir = to_light / dist;
        let ndotl = Vec3::dot(&rec.normal, &l_dir).max(0.0);
        if ndotl <= 0.0 {
            continue;
        }

        // Ray-traced shadow check for primary key light
        if light.cast_shadow {
            let shadow_ray = Ray::new(rec.p + rec.normal * 0.002, l_dir);
            if let Some(occ) = scene.hit(&shadow_ray, 0.002, dist - 0.05) {
                if !matches!(occ.material, Material::DiffuseLight { .. }) {
                    continue;
                }
            }
        }

        let atten = 1.0 / (1.0 + 0.09 * dist + 0.065 * dist2);
        let radiance = light.color * atten;

        // Diffuse term
        let diffuse = albedo * radiance * ndotl;

        // Blinn-Phong crisp specular term
        let half_vec = (l_dir + view_dir).unit_vector();
        let ndoth = Vec3::dot(&rec.normal, &half_vec).max(0.0);
        let spec = radiance * (ndoth.powf(shininess) * spec_strength);

        sum = sum + diffuse + spec;
    }

    sum
}

fn ray_color(r: &Ray, scene: &Scene, depth: i32, elapsed_secs: f64, rng: &mut impl Rng) -> Vec3 {
    if depth <= 0 {
        return Vec3::zero();
    }

    if let Some(rec) = scene.hit(r, 0.001, f64::INFINITY) {
        let unit_dir = r.direction.unit_vector();
        let view_dir = -unit_dir;

        match rec.material {
            Material::DiffuseLight { emit } => {
                // Smooth Fresnel core-to-rim plasma glow instead of a flat solid circle
                let facing = Vec3::dot(&view_dir, &rec.normal).clamp(0.0, 1.0);
                let core = facing.powf(1.6);
                let col = emit * (0.45 + 0.85 * core) + Vec3::ones() * (core.powf(3.0) * 0.9);
                return if depth < MAX_DEPTH {
                    clamp_hdr(col, 2.6)
                } else {
                    col
                };
            }
            Material::GlossyGrid {
                even,
                odd,
                scale,
                fuzz,
            } => {
                let albedo = checker_albedo(even, odd, scale, rec.p);
                let direct = shade_direct(&rec, view_dir, albedo, 48.0, 0.35, scene);

                // Clean Fresnel-weighted mirror reflection on the obsidian studio floor
                let cos_theta = Vec3::dot(&view_dir, &rec.normal).clamp(0.0, 1.0);
                let refl_weight = 0.24 + 0.56 * (1.0 - cos_theta).powi(4);

                let reflected = Vec3::reflect(unit_dir, rec.normal);
                let scattered_dir =
                    (reflected + Vec3::random_unit_vector(rng) * fuzz.clamp(0.0, 0.15))
                        .unit_vector();
                let refl_col = if Vec3::dot(&scattered_dir, &rec.normal) > 0.0 {
                    let bounce = ray_color(
                        &Ray::new(rec.p + rec.normal * 0.002, scattered_dir),
                        scene,
                        depth - 1,
                        elapsed_secs,
                        rng,
                    );
                    clamp_hdr(bounce, 2.5)
                } else {
                    Vec3::zero()
                };

                return direct * (1.0 - refl_weight * 0.45) + refl_col * refl_weight;
            }
            Material::Lambertian { albedo } => {
                let direct = shade_direct(&rec, view_dir, albedo, 24.0, 0.15, scene);
                return direct;
            }
            Material::Metal { albedo, fuzz } => {
                let reflected = Vec3::reflect(unit_dir, rec.normal);
                let scattered = Ray::new(
                    rec.p + rec.normal * 0.002,
                    reflected + Vec3::random_unit_vector(rng) * fuzz.clamp(0.0, 1.0),
                );
                let direct_spec = shade_direct(&rec, view_dir, albedo * 0.08, 96.0, 0.65, scene);
                if Vec3::dot(&scattered.direction, &rec.normal) > 0.0 {
                    let bounce =
                        ray_color(&scattered, scene, depth - 1, elapsed_secs, rng);
                    return direct_spec + albedo * clamp_hdr(bounce, 2.8);
                }
                return direct_spec;
            }
            Material::Dielectric { ir } => {
                let refraction_ratio = if rec.front_face { 1.0 / ir } else { ir };
                let cos_theta = Vec3::dot(&view_dir, &rec.normal).min(1.0);
                let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();

                let cannot_refract = refraction_ratio * sin_theta > 1.0;
                let direction = if cannot_refract
                    || schlick(cos_theta, refraction_ratio) > rng.random::<f64>()
                {
                    Vec3::reflect(unit_dir, rec.normal)
                } else {
                    Vec3::refract(unit_dir, rec.normal, refraction_ratio)
                };

                let bounce = ray_color(
                    &Ray::new(rec.p, direction),
                    scene,
                    depth - 1,
                    elapsed_secs,
                    rng,
                );
                return clamp_hdr(bounce, 3.0);
            }
        }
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
    /// Double-buffered complete frame (eliminates square tile tearing on animated spheres).
    Frame {
        data: Vec<u8>,
        frame_index: u32,
        pixels_rendered: u64,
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

    let mut frame_index: u32 = 0;
    let row_stride = (IMAGE_WIDTH * 3) as usize;

    while Instant::now() < ray_deadline && !stop.load(Ordering::Relaxed) {
        let elapsed_secs = ray_start.elapsed().as_secs_f64();
        let frame_scene = Scene::for_time(elapsed_secs);
        let camera = Camera::orbit(elapsed_secs);

        let mut frame_buf = vec![0u8; (IMAGE_WIDTH * IMAGE_HEIGHT * 3) as usize];
        let stop_flag = Arc::clone(&stop);
        let pixels_counter = Arc::clone(&pixels_total);
        let completed_rows = AtomicU64::new(0);

        frame_buf
            .par_chunks_mut(row_stride)
            .enumerate()
            .for_each(|(y_coord, row_slice)| {
                if Instant::now() >= ray_deadline || stop_flag.load(Ordering::Relaxed) {
                    return;
                }

                let y_inverted = IMAGE_HEIGHT - 1 - y_coord as u32;
                let mut rng = rand::rng();
                let scale = 1.0 / SAMPLES_PER_PIXEL as f64;

                for x_coord in 0..IMAGE_WIDTH {
                    let mut pixel_color = Vec3::zero();
                    for _ in 0..SAMPLES_PER_PIXEL {
                        let s = (x_coord as f64 + rng.random::<f64>()) / (IMAGE_WIDTH - 1) as f64;
                        let t =
                            (y_inverted as f64 + rng.random::<f64>()) / (IMAGE_HEIGHT - 1) as f64;

                        let r = camera.get_ray(s, t);
                        pixel_color = pixel_color
                            + ray_color(&r, &frame_scene, MAX_DEPTH, elapsed_secs, &mut rng);
                    }

                    let idx = (x_coord * 3) as usize;
                    row_slice[idx] = to_srgb_byte(pixel_color.x * scale);
                    row_slice[idx + 1] = to_srgb_byte(pixel_color.y * scale);
                    row_slice[idx + 2] = to_srgb_byte(pixel_color.z * scale);
                }

                pixels_counter.fetch_add(IMAGE_WIDTH as u64, Ordering::Relaxed);
                completed_rows.fetch_add(1, Ordering::Relaxed);
            });

        // Only swap onto screen when all rows of the frame completed (zero tearing!)
        if completed_rows.load(Ordering::Relaxed) == IMAGE_HEIGHT as u64 {
            frame_index = frame_index.saturating_add(1);
            let _ = tx.send(RenderMessage::Frame {
                data: frame_buf,
                frame_index,
                pixels_rendered: pixels_total.load(Ordering::Relaxed),
            });
        }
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
