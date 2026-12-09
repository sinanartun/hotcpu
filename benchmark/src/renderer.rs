use crate::result::{
    BENCHMARK_DURATION_SECS, IMAGE_HEIGHT, IMAGE_WIDTH, SAMPLES_PER_PIXEL,
};
use crate::scene::{HitRecord, Material, Ray, Scene, Vec3};

use rand::seq::SliceRandom;
use rand::Rng;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_DEPTH: i32 = 12;
const TILE_SIZE: u32 = 32;

fn schlick(cosine: f64, ref_idx: f64) -> f64 {
    let mut r0 = (1.0 - ref_idx) / (1.0 + ref_idx);
    r0 = r0 * r0;
    r0 + (1.0 - r0) * (1.0 - cosine).powi(5)
}

fn checker_albedo(even: Vec3, odd: Vec3, scale: f64, p: Vec3) -> Vec3 {
    let s = if scale.abs() < 1e-9 { 1.0 } else { scale };
    let x = (p.x * s).floor() as i64;
    let y = (p.y * s).floor() as i64;
    let z = (p.z * s).floor() as i64;
    if (x + y + z).rem_euclid(2) == 0 {
        even
    } else {
        odd
    }
}

/// Cinematic sky: warm horizon → deep twilight zenith.
fn sky_color(direction: Vec3) -> Vec3 {
    let unit = direction.unit_vector();
    let t = (0.5 * (unit.y + 1.0)).clamp(0.0, 1.0);
    // Ease toward zenith so the horizon band feels wider.
    let t = t * t * (3.0 - 2.0 * t);

    let horizon = Vec3::new(1.0, 0.72, 0.48); // warm amber
    let mid = Vec3::new(0.55, 0.62, 0.85); // soft periwinkle
    let zenith = Vec3::new(0.12, 0.18, 0.42); // deep dusk blue

    if t < 0.55 {
        let u = t / 0.55;
        horizon * (1.0 - u) + mid * u
    } else {
        let u = (t - 0.55) / 0.45;
        mid * (1.0 - u) + zenith * u
    }
}

fn scatter(
    mat: Material,
    r_in: &Ray,
    rec: &HitRecord,
    rng: &mut impl Rng,
) -> Option<(Ray, Vec3 /*attenuation*/)> {
    match mat {
        Material::Lambertian { albedo } => {
            let mut scatter_dir = rec.normal + Vec3::random_unit_vector(rng);
            if scatter_dir.near_zero() {
                scatter_dir = rec.normal;
            }
            Some((Ray::new(rec.p, scatter_dir), albedo))
        }
        Material::Checker { even, odd, scale } => {
            let albedo = checker_albedo(even, odd, scale, rec.p);
            let mut scatter_dir = rec.normal + Vec3::random_unit_vector(rng);
            if scatter_dir.near_zero() {
                scatter_dir = rec.normal;
            }
            Some((Ray::new(rec.p, scatter_dir), albedo))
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
            let direction = if cannot_refract || schlick(cos_theta, refraction_ratio) > rng.random::<f64>()
            {
                Vec3::reflect(unit_dir, rec.normal)
            } else {
                Vec3::refract(unit_dir, rec.normal, refraction_ratio)
            };

            Some((Ray::new(rec.p, direction), attenuation))
        }
        Material::DiffuseLight { .. } => None,
    }
}

fn ray_color(r: &Ray, scene: &Scene, depth: i32, rng: &mut impl Rng) -> Vec3 {
    if depth <= 0 {
        return Vec3::zero();
    }

    if let Some(rec) = scene.hit(r, 0.001, f64::INFINITY) {
        // Lights contribute emission and stop tracing (simple area light).
        if let Material::DiffuseLight { emit } = rec.material {
            return emit;
        }

        if let Some((scattered, attenuation)) = scatter(rec.material, r, &rec, rng) {
            return attenuation * ray_color(&scattered, scene, depth - 1, rng);
        }
        return Vec3::zero();
    }

    sky_color(r.direction)
}

/// Mild tone map so emissive highlights don't blow out, then gamma 2.0.
fn to_srgb_byte(c: f64) -> u8 {
    // Reinhard-ish compression keeps glass/metal highlights soft.
    let mapped = c / (1.0 + c);
    let gamma = mapped.clamp(0.0, 1.0).sqrt();
    (255.999 * gamma) as u8
}

pub enum RenderMessage {
    Tile {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        data: Vec<u8>,
    },
    /// Timed run finished. Includes how much work was done in the fixed window.
    Done {
        duration: Duration,
        pixels_rendered: u64,
        samples_rendered: u64,
    },
}

/// Run the multi-threaded ray tracer for a fixed wall-clock window
/// ([`BENCHMARK_DURATION_SECS`]). Score is based on work completed, not time.
pub fn render(tx: Sender<RenderMessage>, scene: &Scene) {
    let start_time = Instant::now();
    let deadline = start_time + Duration::from_secs(BENCHMARK_DURATION_SECS);
    let stop = Arc::new(AtomicBool::new(false));
    let pixels_total = Arc::new(AtomicU64::new(0));

    // Camera — cinematic three-quarter view of the showcase composition.
    let lookfrom = Vec3::new(10.5, 3.2, 4.8);
    let lookat = Vec3::new(0.0, 1.05, -0.2);
    let vup = Vec3::new(0.0, 1.0, 0.0);
    let dist_to_focus = (lookfrom - lookat).length();
    let vfov: f64 = 24.0; // slightly telephoto for a cleaner look

    let theta = vfov.to_radians();
    let h = (theta / 2.0).tan();
    let aspect_ratio = IMAGE_WIDTH as f64 / IMAGE_HEIGHT as f64;
    let viewport_height = 2.0 * h;
    let viewport_width = aspect_ratio * viewport_height;

    let w = (lookfrom - lookat).unit_vector();
    let u = Vec3::cross(&vup, &w).unit_vector();
    let v = Vec3::cross(&w, &u);

    let origin = lookfrom;
    let horizontal = u * viewport_width * dist_to_focus;
    let vertical = v * viewport_height * dist_to_focus;
    let lower_left_corner = origin - horizontal / 2.0 - vertical / 2.0 - w * dist_to_focus;

    // Base tile list for one full frame; we loop frames until time is up.
    let mut base_tiles = Vec::new();
    for y in (0..IMAGE_HEIGHT).step_by(TILE_SIZE as usize) {
        for x in (0..IMAGE_WIDTH).step_by(TILE_SIZE as usize) {
            base_tiles.push((x, y));
        }
    }

    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        let mut tiles = base_tiles.clone();
        let mut rng = rand::rng();
        tiles.shuffle(&mut rng);

        let stop_flag = Arc::clone(&stop);
        let pixels_counter = Arc::clone(&pixels_total);
        let tx_tiles = tx.clone();

        tiles.into_par_iter().for_each(move |(tile_x, tile_y)| {
            if Instant::now() >= deadline || stop_flag.load(Ordering::Relaxed) {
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
                        let u =
                            (x_coord as f64 + rng.random::<f64>()) / (IMAGE_WIDTH - 1) as f64;
                        let v =
                            (y_inverted as f64 + rng.random::<f64>()) / (IMAGE_HEIGHT - 1) as f64;

                        let r = Ray::new(
                            origin,
                            lower_left_corner + horizontal * u + vertical * v - origin,
                        );
                        pixel_color = pixel_color + ray_color(&r, scene, MAX_DEPTH, &mut rng);
                    }

                    let scale = 1.0 / SAMPLES_PER_PIXEL as f64;
                    let r = pixel_color.x * scale;
                    let g = pixel_color.y * scale;
                    let b = pixel_color.z * scale;

                    tile_data.push(to_srgb_byte(r));
                    tile_data.push(to_srgb_byte(g));
                    tile_data.push(to_srgb_byte(b));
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
    }

    stop.store(true, Ordering::Relaxed);

    let duration = start_time.elapsed();
    let pixels_rendered = pixels_total.load(Ordering::Relaxed);
    let samples_rendered = pixels_rendered * SAMPLES_PER_PIXEL as u64;

    let _ = tx.send(RenderMessage::Done {
        duration,
        pixels_rendered,
        samples_rendered,
    });
}
