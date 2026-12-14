use std::ops::{Add, Div, Mul, Neg, Sub};

// --- Vec3 ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn zero() -> Self {
        Self::new(0.0, 0.0, 0.0)
    }

    pub fn ones() -> Self {
        Self::new(1.0, 1.0, 1.0)
    }

    pub fn length(&self) -> f64 {
        self.length_squared().sqrt()
    }

    pub fn length_squared(&self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn unit_vector(self) -> Self {
        let len = self.length();
        if len < 1e-12 {
            Self::zero()
        } else {
            self / len
        }
    }

    pub fn dot(u: &Vec3, v: &Vec3) -> f64 {
        u.x * v.x + u.y * v.y + u.z * v.z
    }

    pub fn cross(u: &Vec3, v: &Vec3) -> Self {
        Self::new(
            u.y * v.z - u.z * v.y,
            u.z * v.x - u.x * v.z,
            u.x * v.y - u.y * v.x,
        )
    }

    pub fn near_zero(&self) -> bool {
        const S: f64 = 1e-8;
        self.x.abs() < S && self.y.abs() < S && self.z.abs() < S
    }

    pub fn random_unit_vector(rng: &mut impl rand::Rng) -> Self {
        loop {
            let p = Vec3::new(
                rng.random_range(-1.0..1.0),
                rng.random_range(-1.0..1.0),
                rng.random_range(-1.0..1.0),
            );
            let len2 = p.length_squared();
            if (1e-160..1.0).contains(&len2) {
                return p / len2.sqrt();
            }
        }
    }

    pub fn reflect(v: Vec3, n: Vec3) -> Self {
        v - n * 2.0 * Vec3::dot(&v, &n)
    }

    pub fn refract(uv: Vec3, n: Vec3, etai_over_etat: f64) -> Self {
        let cos_theta = Vec3::dot(&(-uv), &n).min(1.0);
        let r_out_perp = (uv + n * cos_theta) * etai_over_etat;
        let r_out_parallel = n * -((1.0 - r_out_perp.length_squared()).abs().sqrt());
        r_out_perp + r_out_parallel
    }

    pub fn clamp01(self) -> Self {
        Self::new(
            self.x.clamp(0.0, 1.0),
            self.y.clamp(0.0, 1.0),
            self.z.clamp(0.0, 1.0),
        )
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, t: f64) -> Self {
        Self::new(self.x * t, self.y * t, self.z * t)
    }
}

impl Mul<Vec3> for Vec3 {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z)
    }
}

impl Div<f64> for Vec3 {
    type Output = Self;
    fn div(self, t: f64) -> Self {
        self * (1.0 / t)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

// --- Ray -------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Self { origin, direction }
    }

    pub fn at(&self, t: f64) -> Vec3 {
        self.origin + self.direction * t
    }
}

// --- Materials -------------------------------------------------------------

#[derive(Clone, Copy)]
pub enum Material {
    /// Matte diffuse surface.
    Lambertian { albedo: Vec3 },
    /// Reflective metal. `fuzz` in 0..=1 (0 = mirror).
    Metal { albedo: Vec3, fuzz: f64 },
    /// Glass / crystal. `ir` = index of refraction (glass ≈ 1.5).
    Dielectric { ir: f64 },
    /// Glossy reflective studio grid floor (blends mirror reflection with dark tiles).
    GlossyGrid {
        even: Vec3,
        odd: Vec3,
        scale: f64,
        fuzz: f64,
    },
    /// Self-illuminating neon/studio light orb.
    DiffuseLight { emit: Vec3 },
}

pub struct HitRecord {
    pub p: Vec3,
    pub normal: Vec3,
    pub t: f64,
    pub front_face: bool,
    pub material: Material,
}

impl HitRecord {
    pub fn set_face_normal(&mut self, r: &Ray, outward_normal: Vec3) {
        self.front_face = Vec3::dot(&r.direction, &outward_normal) < 0.0;
        self.normal = if self.front_face {
            outward_normal
        } else {
            -outward_normal
        };
    }
}

// --- Geometry --------------------------------------------------------------

pub trait Hitable: Sync + Send {
    fn hit(&self, r: &Ray, t_min: f64, t_max: f64) -> Option<HitRecord>;
}

pub struct Sphere {
    pub center: Vec3,
    pub radius: f64,
    pub material: Material,
}

impl Hitable for Sphere {
    fn hit(&self, r: &Ray, t_min: f64, t_max: f64) -> Option<HitRecord> {
        let oc = r.origin - self.center;
        let a = r.direction.length_squared();
        let half_b = Vec3::dot(&oc, &r.direction);
        let c = oc.length_squared() - self.radius * self.radius;
        let discriminant = half_b * half_b - a * c;
        if discriminant < 0.0 {
            return None;
        }

        let sqrtd = discriminant.sqrt();
        let mut root = (-half_b - sqrtd) / a;
        if root < t_min || t_max < root {
            root = (-half_b + sqrtd) / a;
            if root < t_min || t_max < root {
                return None;
            }
        }

        let p = r.at(root);
        let outward = (p - self.center) / self.radius;
        let mut rec = HitRecord {
            t: root,
            p,
            normal: outward,
            front_face: true,
            material: self.material,
        };
        rec.set_face_normal(r, outward);
        Some(rec)
    }
}

// --- Scene -----------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct PointLight {
    pub position: Vec3,
    pub color: Vec3,
    pub cast_shadow: bool,
}

pub struct Scene {
    pub objects: Vec<Box<dyn Hitable>>,
    pub lights: Vec<PointLight>,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            lights: Vec::new(),
        }
    }

    pub fn add(&mut self, object: Box<dyn Hitable>) {
        self.objects.push(object);
    }

    pub fn hit(&self, r: &Ray, t_min: f64, t_max: f64) -> Option<HitRecord> {
        let mut hit_record = None;
        let mut closest_so_far = t_max;

        for object in &self.objects {
            if let Some(rec) = object.hit(r, t_min, closest_so_far) {
                closest_so_far = rec.t;
                hit_record = Some(rec);
            }
        }

        hit_record
    }

    /// Static default snapshot (t = 0).
    pub fn random_scene() -> Self {
        Self::for_time(0.0)
    }

    /// Dynamic, animated "HotCPU Neon Obsidian Studio" scene at elapsed time `t` (seconds).
    /// Orbiting crystal, chrome, and glowing neon energy spheres reflect off a dark
    /// polished obsidian floor while pulsing smoothly throughout the 15-second benchmark.
    pub fn for_time(t: f64) -> Self {
        let mut scene = Scene::new();

        // --- Polished dark obsidian reflective studio floor ---
        scene.add(Box::new(Sphere {
            center: Vec3::new(0.0, -1000.0, 0.0),
            radius: 1000.0,
            material: Material::GlossyGrid {
                even: Vec3::new(0.045, 0.060, 0.095),
                odd: Vec3::new(0.095, 0.125, 0.195),
                scale: 0.70,
                fuzz: 0.025,
            },
        }));

        // --- Studio Key & Rim analytic lights (no giant white ball in the sky!) ---
        let key_angle = 0.65 + t * 0.25;
        scene.lights.push(PointLight {
            position: Vec3::new(7.5 * key_angle.cos(), 9.0, 7.5 * key_angle.sin()),
            color: Vec3::new(26.0, 22.0, 17.5),
            cast_shadow: true,
        });
        scene.lights.push(PointLight {
            position: Vec3::new(-8.0 * key_angle.cos(), 5.5, -8.0 * key_angle.sin()),
            color: Vec3::new(6.0, 14.0, 22.0),
            cast_shadow: false,
        });

        // --- Centerpiece: floating mirror-chrome "HotCPU Core" orb ---
        let core_bob = 1.45 + 0.18 * (t * 1.4).sin();
        scene.add(Box::new(Sphere {
            center: Vec3::new(0.0, core_bob, 0.0),
            radius: 1.35,
            material: Material::Metal {
                albedo: Vec3::new(0.95, 0.96, 0.99),
                fuzz: 0.008,
            },
        }));

        // --- Inner Orbit (3 hero satellites: Crystal Glass, Brushed Gold, Sapphire Metal) ---
        let inner_r = 3.1;
        let inner_base = t * 0.85;

        // 1. Hollow crystal glass orb (refracts the scene and neon lights)
        let g_ang = inner_base;
        let g_pos = Vec3::new(
            inner_r * g_ang.cos(),
            1.05 + 0.22 * (t * 1.8).sin(),
            inner_r * g_ang.sin(),
        );
        scene.add(Box::new(Sphere {
            center: g_pos,
            radius: 0.95,
            material: Material::Dielectric { ir: 1.5 },
        }));
        scene.add(Box::new(Sphere {
            center: g_pos,
            radius: -0.86,
            material: Material::Dielectric { ir: 1.5 },
        }));

        // 2. Warm brushed gold sphere
        let m_ang = inner_base + std::f64::consts::TAU / 3.0;
        let m_pos = Vec3::new(
            inner_r * m_ang.cos(),
            0.95 + 0.18 * (t * 1.8 + 2.1).sin(),
            inner_r * m_ang.sin(),
        );
        scene.add(Box::new(Sphere {
            center: m_pos,
            radius: 0.85,
            material: Material::Metal {
                albedo: Vec3::new(0.98, 0.76, 0.34),
                fuzz: 0.03,
            },
        }));

        // 3. Electric sapphire-cyan metallic sphere
        let c_ang = inner_base + 2.0 * std::f64::consts::TAU / 3.0;
        let c_pos = Vec3::new(
            inner_r * c_ang.cos(),
            0.95 + 0.18 * (t * 1.8 + 4.2).sin(),
            inner_r * c_ang.sin(),
        );
        scene.add(Box::new(Sphere {
            center: c_pos,
            radius: 0.85,
            material: Material::Metal {
                albedo: Vec3::new(0.24, 0.78, 0.98),
                fuzz: 0.025,
            },
        }));

        // --- Outer Kinetic Ring: 12 orbiting jewel + glowing neon plasma spheres ---
        let ring_count = 12;
        let ring_radius = 5.4;
        let ring_spin = -t * 0.45;
        for i in 0..ring_count {
            let frac = i as f64 / ring_count as f64;
            let angle = ring_spin + frac * std::f64::consts::TAU;
            let wave = (angle * 3.0 + t * 2.2).sin();
            let x = ring_radius * angle.cos();
            let z = ring_radius * angle.sin();
            let y = 0.55 + 0.28 * (wave * 0.5 + 0.5);
            let pos = Vec3::new(x, y, z);

            let material = match i % 4 {
                0 => {
                    // Glowing amber / ember energy orb + real point light
                    let pulse = 0.85 + 0.25 * (t * 2.6 + frac * 6.0).sin();
                    scene.lights.push(PointLight {
                        position: pos,
                        color: Vec3::new(2.8 * pulse, 1.35 * pulse, 0.45 * pulse),
                        cast_shadow: false,
                    });
                    Material::DiffuseLight {
                        emit: Vec3::new(2.8 * pulse, 1.35 * pulse, 0.42 * pulse),
                    }
                }
                1 => {
                    // Crystal glass bead
                    Material::Dielectric { ir: 1.5 }
                }
                2 => {
                    // Glowing cyan / aurora plasma orb + real point light
                    let pulse = 0.85 + 0.25 * (t * 2.6 + frac * 6.0 + 1.5).sin();
                    scene.lights.push(PointLight {
                        position: pos,
                        color: Vec3::new(0.35 * pulse, 2.0 * pulse, 3.0 * pulse),
                        cast_shadow: false,
                    });
                    Material::DiffuseLight {
                        emit: Vec3::new(0.35 * pulse, 2.1 * pulse, 3.2 * pulse),
                    }
                }
                _ => {
                    // Anodized magenta / violet metal
                    Material::Metal {
                        albedo: Vec3::new(0.85, 0.34, 0.78).clamp01(),
                        fuzz: 0.035,
                    }
                }
            };

            scene.add(Box::new(Sphere {
                center: pos,
                radius: 0.36,
                material,
            }));
        }

        scene
    }
}
