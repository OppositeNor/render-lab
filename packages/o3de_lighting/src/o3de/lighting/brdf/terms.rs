//! The BRDF's terms (Fresnel, GGX, the diffuse models), and the BRDF texture with its multiscatter compensation.
//!
//! Ported from the Open 3D Engine, Copyright Contributors to the Open 3D Engine
//! Project, used under the MIT License (THIRD_PARTY.md).

use super::*;

pub fn fresnel_schlick_f90(h_dot_v: f32, f0: Vec3, f90: f32) -> Vec3 {
    f0 + (Vec3::splat(f90) - f0) * (1.0 - h_dot_v).powf(5.0)
}

pub fn fresnel_schlick(h_dot_v: f32, f0: Vec3) -> Vec3 {
    fresnel_schlick_f90(h_dot_v, f0, 1.0)
}

pub fn fresnel_schlick_with_roughness(n_dot_v: f32, specular_f0: Vec3, roughness: f32) -> Vec3 {
    let smoothness = 1.0 - roughness;
    specular_f0
        + (Vec3::splat(smoothness).max(specular_f0) - specular_f0)
            * (1.0 - saturate(n_dot_v)).powf(5.0)
}

pub fn normal_distribution_ggx(n_dot_h: f32, roughness_a2: f32) -> f32 {
    // b = (n.h)^2 (a^2 - 1) + 1.
    let b = (n_dot_h * roughness_a2 - n_dot_h) * n_dot_h + 1.0;
    roughness_a2 / (PI * b * b)
}

pub fn geometric_shadowing_masking_ggx_correlated(
    n_dot_v: f32,
    n_dot_l: f32,
    roughness_a2: f32,
) -> f32 {
    // Height-correlated Smith: each direction's term weighted by the other's cosine.
    let ggx_v = n_dot_l * ((-n_dot_v * roughness_a2 + n_dot_v) * n_dot_v + roughness_a2).sqrt();
    let ggx_l = n_dot_v * ((-n_dot_l * roughness_a2 + n_dot_l) * n_dot_l + roughness_a2).sqrt();
    0.5 / (ggx_v + ggx_l).max(GGX_EPSILON)
}

pub fn importance_sample_ggx(xi: Vec2, roughness_a: f32, normal_ws: Vec3) -> Vec3 {
    let roughness_a2 = roughness_a * roughness_a;
    // A microfacet normal from the GGX distribution, in tangent space, then into the world.
    let phi = 2.0 * PI * xi.x;
    let cos_theta = ((1.0 - xi.y) / (1.0 + (roughness_a2 - 1.0) * xi.y)).sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();
    let micronormal_ts = Vec3::new(sin_theta * phi.cos(), sin_theta * phi.sin(), cos_theta);
    let up_vector = if normal_ws.z.abs() < 0.999 {
        Vec3::Z
    } else {
        Vec3::X
    };
    let tangent_ws = up_vector.cross(normal_ws).normalize();
    let bitangent_ws = normal_ws.cross(tangent_ws);
    tangent_ws * micronormal_ts.x + bitangent_ws * micronormal_ts.y + normal_ws * micronormal_ts.z
}

/// GetHammersleyPoint.
pub fn hammersley(point_index: u32, total_point_count: u32) -> Vec2 {
    Vec2::new(
        point_index as f32 / total_point_count as f32,
        // The radical inverse in base 2: the index's bits mirrored, over 2^32.
        point_index.reverse_bits() as f32 * 2.328_306_4e-10,
    )
}

pub fn diffuse_lambertian(
    albedo: Vec3,
    normal: Vec3,
    dir_to_light: Vec3,
    diffuse_response: Vec3,
) -> Vec3 {
    let n_dot_l = saturate(normal.dot(dir_to_light));
    albedo * n_dot_l * INV_PI * diffuse_response
}

pub fn normalized_disney_diffuse(
    albedo: Vec3,
    normal: Vec3,
    dir_to_camera: Vec3,
    dir_to_light: Vec3,
    roughness_linear: f32,
) -> Vec3 {
    let half_vector = (dir_to_light + dir_to_camera).normalize();
    let n_dot_v = saturate(normal.dot(dir_to_camera));
    let n_dot_l = saturate(normal.dot(dir_to_light));
    let h_dot_v = saturate(half_vector.dot(dir_to_camera));
    // Burley's diffuse, renormalised so it does not add energy.
    let energy_bias = 0.5 * roughness_linear;
    let energy_factor = 1.0 + (1.0 / 1.51 - 1.0) * roughness_linear;
    let fd90 = energy_bias + 2.0 * h_dot_v * h_dot_v * roughness_linear;
    let light_scatter = fresnel_schlick_f90(n_dot_l, Vec3::ONE, fd90).x;
    let view_scatter = fresnel_schlick_f90(n_dot_v, Vec3::ONE, fd90).x;
    albedo * light_scatter * view_scatter * energy_factor * n_dot_l * INV_PI
}

/// The microfacet terms SpecularGGX multiplies, and the angles they read.
#[derive(Clone, Copy, Debug)]
pub struct GgxTerms {
    pub d: f32,
    /// The visibility G / (4 NdotL NdotV), as GeometricShadowingMaskingGGXCorrelated returns it.
    pub g: f32,
    pub f: Vec3,
    pub n_dot_l: f32,
    pub n_dot_h: f32,
    pub h_dot_v: f32,
    pub half_vector: Vec3,
}

pub fn ggx_terms(
    dir_to_camera: Vec3,
    dir_to_light: Vec3,
    normal: Vec3,
    specular_f0: Vec3,
    n_dot_v: f32,
    roughness_a2: f32,
) -> GgxTerms {
    let half_vector = (dir_to_light + dir_to_camera).normalize();
    let n_dot_h = saturate(normal.dot(half_vector));
    let n_dot_l = saturate(normal.dot(dir_to_light));
    let h_dot_v = saturate(half_vector.dot(dir_to_camera));
    let d = normal_distribution_ggx(n_dot_h, roughness_a2).max(0.0);
    let g = geometric_shadowing_masking_ggx_correlated(n_dot_v, n_dot_l, roughness_a2).max(0.0);
    GgxTerms {
        d,
        g,
        f: fresnel_schlick(h_dot_v, specular_f0),
        n_dot_l,
        n_dot_h,
        h_dot_v,
        half_vector,
    }
}

pub fn specular_ggx(
    dir_to_camera: Vec3,
    dir_to_light: Vec3,
    normal: Vec3,
    specular_f0: Vec3,
    n_dot_v: f32,
    roughness_a2: f32,
    multi_scatter_compensation: Vec3,
) -> Vec3 {
    let t = ggx_terms(
        dir_to_camera,
        dir_to_light,
        normal,
        specular_f0,
        n_dot_v,
        roughness_a2,
    );
    ((t.d * t.g) * t.n_dot_l * t.f) * multi_scatter_compensation
}

/// The BRDF texture BRDFTextureCS fills once at startup: (A, B) per texel,
/// row-major from the top row, NdotV across and smoothness (1 - roughness) up.
pub struct BrdfMap {
    pub texels: Vec<Vec2>,
}

/// BRDFTextureCS::MainCS for dispatch (x, y), which it stores at row size - 1 - y.
pub fn brdf_texel(x: u32, y: u32, texture_size: u32) -> Vec2 {
    let roughness = (y as f32 + 0.5) / texture_size as f32;
    let roughness_a = roughness * roughness;
    let roughness_a2 = roughness_a * roughness_a;
    let n_dot_v = (x as f32 + 0.5) / texture_size as f32;
    // A view at this n.v, and GGX samples of this roughness around the normal.
    let v = Vec3::new((1.0 - n_dot_v * n_dot_v).sqrt(), 0.0, n_dot_v);
    let n = Vec3::Z;
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for i in 0..BRDF_MAP_SAMPLES {
        let xi = hammersley(i, BRDF_MAP_SAMPLES);
        let h = importance_sample_ggx(xi, roughness_a, n);
        let l = (2.0 * v.dot(h) * h - v).normalize();
        let n_dot_l = l.z.max(0.0);
        let n_dot_h = h.z.max(0.0);
        let v_dot_h = v.dot(h).max(0.0);
        if n_dot_l > 0.0 {
            // Each sample splits into the scale (a) and bias (b) of F0 by its Fresnel weight.
            let g = geometric_shadowing_masking_ggx_correlated(n_dot_v, n_dot_l, roughness_a2);
            let g_vis = (g * 4.0 * v_dot_h * n_dot_l) / n_dot_h;
            let fc = (1.0 - v_dot_h).powf(5.0);
            a += (1.0 - fc) * g_vis;
            b += fc * g_vis;
        }
    }
    Vec2::new(a, b) / BRDF_MAP_SAMPLES as f32
}

impl BrdfMap {
    /// The whole texture, on every core.
    pub fn generate() -> BrdfMap {
        let size = BRDF_MAP_SIZE;
        let texels = par_map(0..size * size, |i| {
            // Texels row by row; row 0 is the highest y (smoothness grows downwards).
            let (row, x) = (i / size, (i % size) as u32);
            let y = (size - 1 - row) as u32;
            brdf_texel(x, y, size as u32)
        });
        BrdfMap { texels }
    }

    /// Generated once per run.
    pub fn get() -> &'static BrdfMap {
        static MAP: OnceLock<BrdfMap> = OnceLock::new();
        MAP.get_or_init(BrdfMap::generate)
    }

    pub fn texel(&self, x: usize, row: usize) -> Vec2 {
        self.texels[row * BRDF_MAP_SIZE + x]
    }

    /// SampleBrdfMap: bilinear, clamped (the shader's sampleBrdfMap).
    pub fn sample(&self, uv: Vec2) -> Vec2 {
        let size = BRDF_MAP_SIZE as f32;
        // Bilinear between the four texels around the point, clamped to the edge.
        let p = (uv * size - 0.5).clamp(Vec2::ZERO, Vec2::splat(size - 1.0));
        let (x0, y0) = (p.x.floor() as usize, p.y.floor() as usize);
        let (x1, y1) = (
            (x0 + 1).min(BRDF_MAP_SIZE - 1),
            (y0 + 1).min(BRDF_MAP_SIZE - 1),
        );
        let w = p - p.floor();
        let lerp = |a: Vec2, b: Vec2, t: f32| a + (b - a) * t;
        lerp(
            lerp(self.texel(x0, y0), self.texel(x1, y0), w.x),
            lerp(self.texel(x0, y1), self.texel(x1, y1), w.x),
            w.y,
        )
    }

    /// The shader's gShadingData.
    pub fn shading_data() -> Vec<[f32; 4]> {
        BrdfMap::get()
            .texels
            .iter()
            .map(|t| [t.x, t.y, 0.0, 0.0])
            .collect()
    }
}

pub fn multi_scatter_compensation(specular_f0: Vec3, brdf: Vec2, enabled: bool) -> Vec3 {
    if !enabled {
        return Vec3::ONE;
    }
    // The energy single scattering loses, given back in proportion to F0.
    let compensation = specular_f0 * ((1.0 / (brdf.x + brdf.y)) - 1.0);
    compensation + 1.0
}
