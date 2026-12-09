//! The CPU mirror of the DDGI shaders (shaders/ddgi_shading.wgsl,
//! shaders/ddgi_passes.wgsl), function by function: the probe grid, the
//! octahedral maps and their atlases, the rays' directions, the update of a
//! texel (Eq. 1) and of its distances, and the irradiance query (§5.2). The
//! selftest runs them on the GPU's own inputs and compares.

use glam::{Mat3, Quat, Vec2, Vec3, Vec4};
use lab::shot::ShotState;
use std::f32::consts::PI;

/// The probe grid's box (ddgi_shading.wgsl `DDGI_GRID_LO`, `DDGI_GRID_HI`).
pub const GRID_LO: Vec3 = Vec3::new(-2.7, 0.3, -2.7);
pub const GRID_HI: Vec3 = Vec3::new(2.7, 2.7, 2.7);
/// The octahedral maps' interior side, in texels.
pub const IRRADIANCE_SIDE: i32 = 8;
pub const DISTANCE_SIDE: i32 = 16;
/// The atlases' sizes (shading.toml's images).
pub const IRRADIANCE_ATLAS: [u32; 2] = [640, 80];
pub const DISTANCE_ATLAS: [u32; 2] = [1152, 144];

/// The probe grid of a shot: its probes per axis (powers of two, `ddgiGridX/Y/Z`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub counts: [i32; 3],
}

impl Grid {
    pub fn of(state: &ShotState) -> Grid {
        let e = |k: &str| 1 << (state.p(k).round_ties_even() as i32).clamp(1, 3);
        Grid {
            counts: [e("ddgiGridX"), e("ddgiGridY"), e("ddgiGridZ")],
        }
    }

    pub fn probes(&self) -> u32 {
        (self.counts[0] * self.counts[1] * self.counts[2]) as u32
    }

    pub fn step(&self) -> Vec3 {
        let c = Vec3::new(
            self.counts[0] as f32,
            self.counts[1] as f32,
            self.counts[2] as f32,
        );
        (GRID_HI - GRID_LO) / (c - Vec3::ONE)
    }

    /// x fastest, then y, then z (ddgiIndex).
    pub fn index(&self, g: [i32; 3]) -> u32 {
        let c = self.counts;
        (g[0] + g[1] * c[0] + g[2] * c[0] * c[1]) as u32
    }

    pub fn coord(&self, p: u32) -> [i32; 3] {
        let c = self.counts;
        let i = p as i32;
        [i % c[0], (i / c[0]) % c[1], i / (c[0] * c[1])]
    }

    pub fn position(&self, p: u32) -> Vec3 {
        let g = self.coord(p);
        GRID_LO + self.step() * Vec3::new(g[0] as f32, g[1] as f32, g[2] as f32)
    }

    /// The longest distance a probe stores (ddgiMaxDistance): 1.5 times the diagonal between neighbouring probes (the
    /// lab's choice; the paper gives none).
    pub fn max_distance(&self) -> f32 {
        1.5 * self.step().length()
    }

    /// The atlas texel of a probe's interior texel t (ddgiAtlasTexel).
    pub fn atlas_texel(&self, p: u32, t: [i32; 2], side: i32) -> [i32; 2] {
        let per_row = self.counts[0] * self.counts[1];
        let tile = [p as i32 % per_row, p as i32 / per_row];
        [
            tile[0] * (side + 2) + 1 + t[0],
            tile[1] * (side + 2) + 1 + t[1],
        ]
    }

    /// Which probe and interior texel an atlas texel is (ddgiAtlasPlace); None outside the probes' tiles.
    pub fn atlas_place(&self, q: [i32; 2], side: i32) -> Option<(u32, [i32; 2])> {
        let per_row = self.counts[0] * self.counts[1];
        let r = q;
        let tile = [r[0].div_euclid(side + 2), r[1].div_euclid(side + 2)];
        if r[0] < 0 || r[1] < 0 || tile[0] >= per_row || tile[1] >= self.counts[2] {
            return None;
        }
        let t = [
            r[0] - tile[0] * (side + 2) - 1,
            r[1] - tile[1] * (side + 2) - 1,
        ];
        Some(((tile[0] + tile[1] * per_row) as u32, t))
    }
}

fn sign_not_zero(v: Vec2) -> Vec2 {
    Vec2::new(
        if v.x >= 0.0 {
            1.0
        } else {
            -1.0
        },
        if v.y >= 0.0 {
            1.0
        } else {
            -1.0
        },
    )
}

/// Cigolle et al. 2014, Listing 1 (ddgiOctEncode).
pub fn oct_encode(v: Vec3) -> Vec2 {
    let p = Vec2::new(v.x, v.y) / (v.x.abs() + v.y.abs() + v.z.abs());
    if v.z <= 0.0 {
        (Vec2::ONE - Vec2::new(p.y, p.x).abs()) * sign_not_zero(p)
    } else {
        p
    }
}

/// Cigolle et al. 2014, Listing 2 (ddgiOctDecode).
pub fn oct_decode(e: Vec2) -> Vec3 {
    let mut v = Vec3::new(e.x, e.y, 1.0 - e.x.abs() - e.y.abs());
    if v.z < 0.0 {
        let xy = (Vec2::ONE - Vec2::new(v.y, v.x).abs()) * sign_not_zero(Vec2::new(v.x, v.y));
        v = Vec3::new(xy.x, xy.y, v.z);
    }
    v.normalize()
}

/// The interior texel a gutter texel copies (ddgiGutterSource).
pub fn gutter_source(t: [i32; 2], side: i32) -> [i32; 2] {
    let s = side - 1;
    let outside = |x: i32| x < 0 || x > s;
    match (outside(t[0]), outside(t[1])) {
        (true, true) => [s - t[0].clamp(0, s), s - t[1].clamp(0, s)],
        (true, false) => [t[0].clamp(0, s), s - t[1]],
        (false, true) => [s - t[0], t[1].clamp(0, s)],
        (false, false) => t,
    }
}

/// The direction of a probe's interior texel (ddgiTexelDirection).
pub fn texel_direction(t: [i32; 2], side: i32) -> Vec3 {
    let o =
        (Vec2::new(t[0] as f32, t[1] as f32) + Vec2::splat(0.5)) * (2.0 / side as f32) - Vec2::ONE;
    oct_decode(o)
}

/// Point i of a spherical Fibonacci spiral of n (ddgiFibonacci).
pub fn fibonacci(i: f32, n: f32) -> Vec3 {
    let golden = 5.0f32.sqrt() * 0.5 + 0.5;
    let k = i * (golden - 1.0);
    let phi = 2.0 * PI * (k - k.floor());
    let cos_theta = 1.0 - (2.0 * i + 1.0) / n;
    let sin_theta = (1.0 - cos_theta * cos_theta).clamp(0.0, 1.0).sqrt();
    Vec3::new(phi.cos() * sin_theta, phi.sin() * sin_theta, cos_theta)
}

/// The frame's random rotation of the spiral (§4.2): uniform over rotations (Shoemake's quaternion from three
/// uniform numbers), from the frame's seed.
pub fn rotation(seed: u32) -> Mat3 {
    let u =
        |k: u32| lab::scene::hash_unit(lab::scene::hash_u32(seed.wrapping_mul(3).wrapping_add(k)));
    let (u1, u2, u3) = (u(0), u(1), u(2));
    let (a, b) = ((1.0 - u1).sqrt(), u1.sqrt());
    let q = Quat::from_xyzw(
        a * (2.0 * PI * u2).sin(),
        a * (2.0 * PI * u2).cos(),
        b * (2.0 * PI * u3).sin(),
        b * (2.0 * PI * u3).cos(),
    );
    Mat3::from_quat(q.normalize())
}

/// Ray r of n under a rotation (ddgiRayDirection).
pub fn ray_direction(rotation: Mat3, r: u32, n: u32) -> Vec3 {
    (rotation * fibonacci(r as f32, n as f32)).normalize()
}

/// The direction toward the sun (ddgiSunDirection), from degrees.
pub fn sun_direction(azimuth: f32, elevation: f32) -> Vec3 {
    let (az, el) = (azimuth.to_radians(), elevation.to_radians());
    Vec3::new(az.sin() * el.cos(), el.sin(), az.cos() * el.cos())
}

/// An atlas read back: texels row after row, four floats each.
pub struct Atlas {
    pub size: [u32; 2],
    pub texels: Vec<Vec4>,
}

impl Atlas {
    pub fn at(&self, q: [i32; 2]) -> Vec4 {
        self.texels[q[1] as usize * self.size[0] as usize + q[0] as usize]
    }

    /// A probe's map in direction d, filtered bilinearly by hand across its gutter (ddgiAtlasSample).
    pub fn sample(&self, grid: &Grid, p: u32, d: Vec3, side: i32) -> Vec4 {
        let u = (oct_encode(d) + Vec2::ONE) * 0.5;
        let origin = grid.atlas_texel(p, [0, 0], side);
        let x = Vec2::new(origin[0] as f32, origin[1] as f32) + u * side as f32 - Vec2::splat(0.5);
        let i = [x.x.floor() as i32, x.y.floor() as i32];
        let f = x - x.floor();
        let a = self.at(i);
        let b = self.at([i[0] + 1, i[1]]);
        let c = self.at([i[0], i[1] + 1]);
        let e = self.at([i[0] + 1, i[1] + 1]);
        a.lerp(b, f.x).lerp(c.lerp(e, f.x), f.y)
    }
}

/// The weighted mean of one probe's rays toward a texel direction, Eq. 1's new value (ddgiUpdateIrradianceCS):
/// each ray weighted by its clamped cosine, rays below 1e-6 left out; None when no ray counts.
pub fn irradiance_mean(texel: Vec3, rays: &[(Vec3, Vec3)]) -> Option<Vec3> {
    let mut sum = Vec3::ZERO;
    let mut weights = 0.0;
    for &(dir, radiance) in rays {
        let w = texel.dot(dir).max(0.0);
        if w >= 1e-6 {
            sum += w * radiance;
            weights += w;
        }
    }
    (weights > 1e-6).then(|| sum / weights)
}

/// The distances' weighted means toward a texel direction (ddgiUpdateDistanceCS): each ray's distance (a miss, or
/// past `far`, counts as `far`) and its square, weighted by the cosine to the power `sharpness`, rays below 0.001
/// left out.
pub fn distance_mean(texel: Vec3, rays: &[(Vec3, f32)], sharpness: f32, far: f32) -> Option<Vec2> {
    let mut sum = Vec2::ZERO;
    let mut weights = 0.0;
    for &(dir, t) in rays {
        let w = texel.dot(dir).max(0.0).powf(sharpness);
        if w >= 0.001 {
            let d = if t < 0.0 {
                far
            } else {
                t.min(far)
            };
            sum += w * Vec2::new(d, d * d);
            weights += w;
        }
    }
    (weights > 1e-6).then(|| sum / weights)
}

/// Eq. 1's blend of a texel: the new value at the rate 1 - α (α = 0 on a frame that starts from nothing).
pub fn blend<T: std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>>(
    new: T,
    old: T,
    hysteresis: f32,
) -> T {
    new * (1.0 - hysteresis) + old * hysteresis
}

/// The query's switches and its bias (the shading's tags).
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    pub backface: bool,
    pub visibility: bool,
    pub crush: bool,
    pub bias: f32,
}

impl Weights {
    pub fn of(state: &ShotState) -> Weights {
        Weights {
            backface: state.p("ddgiBackface") > 0.5,
            visibility: state.p("ddgiVisibility") > 0.5,
            crush: state.p("ddgiCrush") > 0.5,
            bias: state.p("ddgiBias"),
        }
    }
}

/// One probe of a point's cage, as the query weighs it (ddgi_shading.wgsl `CageProbe`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CageProbe {
    pub probe: u32,
    pub backface: f32,
    pub visibility: f32,
    pub weight: f32,
    pub trilinear: f32,
    pub irradiance: Vec3,
}

/// The query's result: the irradiance at the point, and its cage.
#[derive(Clone, Copy, Debug, Default)]
pub struct Query {
    pub irradiance: Vec3,
    pub probes: [CageProbe; 8],
}

/// The lab's mean bias (metres) and least variance (m²) of the visibility test: §5.2 asks for a mean- and
/// variance-biased Chebyshev test, as variance shadow maps do, and gives no values.
pub const MEAN_BIAS: f32 = 0.02;
pub const MIN_VARIANCE: f32 = 1e-4;
/// The share of the range below which the query reduces a probe's irradiance (§5.2, second bullet: 5%); the range is
/// the lab's display range, a texel value (E / π, a white surface's radiance) of 1 shown as white.
pub const LOW_IRRADIANCE: f32 = 0.05;

/// Chebyshev's one-tailed bound (§5.2, Donnelly and Lauritzen 2006, Eq. 5) on the share of the probe's rays toward
/// the point that reach at least `dist`, from their mean and mean square: 1 up to the mean.
pub fn chebyshev_bound(mean: f32, mean_square: f32, dist: f32) -> f32 {
    if dist <= mean {
        return 1.0;
    }
    let variance = (mean_square - mean * mean).max(0.0);
    let beyond = dist - mean;
    variance / (variance + beyond * beyond).max(1e-12)
}

/// The visibility weight: the bound with the lab's mean and variance biases (ddgiVisibilityWeight).
pub fn chebyshev(mean: f32, mean_square: f32, dist: f32) -> f32 {
    let variance = (mean_square - mean * mean).max(MIN_VARIANCE);
    let biased = mean + MEAN_BIAS;
    chebyshev_bound(biased, variance + biased * biased, dist)
}

/// The low-irradiance weighting (ddgiLowIrradiance): a probe's texel e (E / π) whose luminance is below 5% of the
/// range is scaled by its share of that 5%, so the reduction shrinks as e grows (the lab's curve; §5.2 names none).
pub fn low_irradiance(e: Vec3) -> Vec3 {
    let luminance = e.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    if luminance >= LOW_IRRADIANCE {
        return e;
    }
    e * (luminance.max(0.0) / LOW_IRRADIANCE)
}
/// The irradiance at X with normal n, seen from wo (ddgiQuery).
pub fn query(
    grid: &Grid,
    irradiance: &Atlas,
    distance: &Atlas,
    weights: Weights,
    point: [Vec3; 3],
) -> Query {
    let [x, n, wo] = point;
    let mut q = Query::default();
    let step = grid.step();
    let c = grid.counts;
    let rel = ((x - GRID_LO) / step).floor();
    let base = [
        (rel.x as i32).clamp(0, c[0] - 1),
        (rel.y as i32).clamp(0, c[1] - 1),
        (rel.z as i32).clamp(0, c[2] - 1),
    ];
    let base_pos = GRID_LO + step * Vec3::new(base[0] as f32, base[1] as f32, base[2] as f32);
    let alpha = ((x - base_pos) / step).clamp(Vec3::ZERO, Vec3::ONE);
    let mut sum = Vec3::ZERO;
    let mut sum_weight = 0.0;
    for i in 0..8 {
        // Corner i of the cage: its probe, its trilinear weight, and its other weights.
        let off = [i & 1, (i >> 1) & 1, (i >> 2) & 1];
        let g = [0, 1, 2].map(|k| (base[k] + off[k]).clamp(0, c[k] - 1));
        let p = grid.index(g);
        let probe = grid.position(p);
        let v = x - probe + (n + wo) * (0.5 * weights.bias);
        let dist = v.length();
        let tri = (Vec3::ONE - alpha)
            + Vec3::new(off[0] as f32, off[1] as f32, off[2] as f32) * (2.0 * alpha - Vec3::ONE);
        let trilinear = tri.x * tri.y * tri.z;
        let mut w = 1.0;
        let mut back = 1.0;
        if weights.backface {
            // At the probe itself the direction is the normal's (a zero vector has none).
            back = (probe - x).try_normalize().unwrap_or(n).dot(n).max(0.0);
            w *= back;
        }
        let mut vis = 1.0;
        if weights.visibility {
            let dir = if dist > 1e-6 {
                v / dist
            } else {
                n
            };
            let m = distance.sample(grid, p, dir, DISTANCE_SIDE);
            vis = chebyshev(m.x, m.y, dist);
            w *= vis;
        }
        w = w.max(1e-6) * trilinear;
        let mut e = irradiance.sample(grid, p, n, IRRADIANCE_SIDE).truncate();
        q.probes[i as usize] = CageProbe {
            probe: p,
            backface: back,
            visibility: vis,
            weight: w,
            trilinear,
            irradiance: e,
        };
        if weights.crush {
            e = low_irradiance(e);
        }
        sum += w * e;
        sum_weight += w;
    }
    q.irradiance = PI * sum / sum_weight.max(1e-12);
    q
}
