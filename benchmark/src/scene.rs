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
            u.z * v.x - u.x * v.y,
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

    /// Soft clamp helpers used by the palette.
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
    /// Glass / water. `ir` = index of refraction (glass ≈ 1.5).
    Dielectric { ir: f64 },
    /// Checkerboard diffuse (even / odd cell colors).
    Checker {
        even: Vec3,
        odd: Vec3,
        scale: f64,
    },
    /// Self-illuminating surface (used as a soft key light).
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

pub struct Scene {
    pub objects: Vec<Box<dyn Hitable>>,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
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

    /// Deterministic “showcase” scene — same image on every machine.
    /// Curated composition: glass + chrome heroes, warm/cool matte accents,
    /// checker floor, soft key light, and a jewel ring for color.
    pub fn random_scene() -> Self {
        // Kept the method name so call sites stay stable; content is fixed.
        let mut scene = Scene::new();

        // --- Floor: large checkerboard (slate + soft teal) ---
        scene.add(Box::new(Sphere {
            center: Vec3::new(0.0, -1000.0, 0.0),
            radius: 1000.0,
            material: Material::Checker {
                even: Vec3::new(0.12, 0.14, 0.18),
                odd: Vec3::new(0.22, 0.38, 0.42),
                scale: 0.35,
            },
        }));

        // --- Soft key light (warm sun) ---
        scene.add(Box::new(Sphere {
            center: Vec3::new(6.0, 8.0, -4.0),
            radius: 2.2,
            material: Material::DiffuseLight {
                emit: Vec3::new(8.0, 7.2, 5.5),
            },
        }));
        // Cool fill light opposite side (dimmer)
        scene.add(Box::new(Sphere {
            center: Vec3::new(-7.0, 5.5, 3.0),
            radius: 1.4,
            material: Material::DiffuseLight {
                emit: Vec3::new(2.0, 2.6, 4.0),
            },
        }));

        // --- Hero spheres (classic three-ball composition) ---
        // Large glass orb — front-left
        scene.add(Box::new(Sphere {
            center: Vec3::new(-2.1, 1.15, 0.4),
            radius: 1.15,
            material: Material::Dielectric { ir: 1.5 },
        }));
        // Nested glass bubble for extra refraction interest
        scene.add(Box::new(Sphere {
            center: Vec3::new(-2.1, 1.15, 0.4),
            radius: -1.05,
            material: Material::Dielectric { ir: 1.5 },
        }));

        // Mirror chrome — center-back
        scene.add(Box::new(Sphere {
            center: Vec3::new(0.15, 1.35, -1.6),
            radius: 1.35,
            material: Material::Metal {
                albedo: Vec3::new(0.92, 0.93, 0.96),
                fuzz: 0.0,
            },
        }));

        // Warm matte coral — right
        scene.add(Box::new(Sphere {
            center: Vec3::new(2.35, 1.0, 0.55),
            radius: 1.0,
            material: Material::Lambertian {
                albedo: Vec3::new(0.92, 0.42, 0.28),
            },
        }));

        // Soft cyan matte behind glass for color bounce
        scene.add(Box::new(Sphere {
            center: Vec3::new(-3.6, 0.55, -1.8),
            radius: 0.55,
            material: Material::Lambertian {
                albedo: Vec3::new(0.15, 0.65, 0.75),
            },
        }));

        // Gold-ish metal accent
        scene.add(Box::new(Sphere {
            center: Vec3::new(3.4, 0.45, -1.4),
            radius: 0.45,
            material: Material::Metal {
                albedo: Vec3::new(0.95, 0.78, 0.35),
                fuzz: 0.08,
            },
        }));

        // --- Jewel ring of small spheres (HotCPU cyan → magenta gradient) ---
        let ring_count = 14;
        let ring_radius = 4.6;
        for i in 0..ring_count {
            let t = i as f64 / ring_count as f64;
            let angle = t * std::f64::consts::TAU;
            let x = ring_radius * angle.cos();
            let z = ring_radius * angle.sin() - 0.4;
            let y = 0.32 + 0.08 * (angle * 2.0).sin();

            // Smooth palette: cyan → violet → coral
            let albedo = if t < 0.5 {
                let u = t * 2.0;
                Vec3::new(0.15 + 0.45 * u, 0.75 - 0.25 * u, 0.9 - 0.1 * u)
            } else {
                let u = (t - 0.5) * 2.0;
                Vec3::new(0.6 + 0.35 * u, 0.5 - 0.15 * u, 0.8 - 0.45 * u)
            };

            let material = if i % 3 == 0 {
                Material::Dielectric { ir: 1.5 }
            } else if i % 3 == 1 {
                Material::Metal {
                    albedo: albedo.clamp01(),
                    fuzz: 0.05,
                }
            } else {
                Material::Lambertian {
                    albedo: albedo.clamp01(),
                }
            };

            scene.add(Box::new(Sphere {
                center: Vec3::new(x, y, z),
                radius: 0.32,
                material,
            }));
        }

        // A few mid-size decorative spheres for depth / reflections
        let accents = [
            (Vec3::new(-1.2, 0.28, 2.4), 0.28, Material::Metal {
                albedo: Vec3::new(0.7, 0.85, 0.95),
                fuzz: 0.15,
            }),
            (Vec3::new(1.5, 0.22, 2.1), 0.22, Material::Dielectric { ir: 1.5 }),
            (Vec3::new(0.4, 0.18, 2.6), 0.18, Material::Lambertian {
                albedo: Vec3::new(0.55, 0.25, 0.7),
            }),
            (Vec3::new(-4.2, 0.7, 1.2), 0.7, Material::Metal {
                albedo: Vec3::new(0.85, 0.85, 0.9),
                fuzz: 0.02,
            }),
        ];
        for (center, radius, material) in accents {
            scene.add(Box::new(Sphere {
                center,
                radius,
                material,
            }));
        }

        scene
    }
}
