//! The CPU mirror of shaders/standard_lighting.wgsl: O3DE Atom's StandardPBR
//! surface setup, BRDF, BRDF texture, multiscatter compensation, and simple
//! point light, function by function and in the same order of operations.
//! The demonstrations read their numbers from here; `selftest` compares
//! every function with the GPU.
//!
//! Ported from the Open 3D Engine, Copyright Contributors to the Open 3D Engine
//! Project, used under the MIT License (THIRD_PARTY.md).

use glam::{Vec2, Vec3};
use lab::layout::ObjectData;
use lab::utility::parallel::par_map;
use std::sync::OnceLock;
mod pixels;
pub use pixels::*;
mod terms;
pub use terms::*;

/// Atom/RPI/Math.azsli.
#[allow(clippy::approx_constant, clippy::excessive_precision)] // the engine's literal
pub const PI: f32 = 3.14159265;
#[allow(clippy::approx_constant)] // the engine's literal
pub const INV_PI: f32 = 0.31830988;
pub const GGX_EPSILON: f32 = 1e-8;
/// MaterialUtils.azsli.
pub const MAX_DIELECTRIC_SPECULAR_F0: f32 = 0.08;
pub const MIN_ROUGHNESS_LINEAR: f32 = 0.024;
/// Textures/BRDFTexture.attimage.
pub const BRDF_MAP_SIZE: usize = 256;
/// BRDFTextureCS's NumSamples.
pub const BRDF_MAP_SAMPLES: u32 = 1024;

/// What the scene pass shows (gShading.viewMode): a choice (`render-lab
/// values`), whose WGSL constants (VIEW_*) the lab writes into
/// build/generated/view_mode.wgsl, which the shader composes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, lab::Choice, serde::Serialize, serde::Deserialize)]
#[choice(package = "o3de_lighting", wgsl = "VIEW")]
#[serde(rename_all = "camelCase")]
pub enum ViewMode {
    /// The lit result.
    #[choice(text = "controls-final")]
    Final,
    #[choice(text = "controls-diffuse_lighting")]
    Diffuse,
    #[choice(text = "controls-specular_lighting")]
    Specular,
    #[choice(label = "D (GGX)")]
    D,
    #[choice(label = "G (Smith)")]
    G,
    #[choice(label = "F (Schlick)")]
    F,
    #[choice(text = "controls-multiscatter_compensation")]
    Multiscatter,
    #[choice(label = "diffuseResponse")]
    DiffuseResponse,
    #[choice(label = "NdotL")]
    Ndotl,
    #[choice(text = "controls-radius_attenuation")]
    Attenuation,
    #[choice(text = "common-diffuse_ibl")]
    IblDiffuse,
    #[choice(text = "common-specular_ibl")]
    IblSpecular,
    /// The lights in the pixel's tile and depth bin (the forward pass's list; 0 without tiles).
    #[choice(text = "controls-lights_per_tile")]
    LightCount,
    /// The reflection probes' stencil and blend weight.
    #[choice(text = "controls-probe_stencil")]
    ProbeStencil,
    #[choice(text = "controls-probe_blend_weight")]
    ProbeWeight,
    /// The upsampled SSAO, which is screen space: the CPU mirror shows the final pixel.
    #[choice(label = "SSAO")]
    Ssao,
    /// How much MSAAResolveCustom changes the specular, relative to a plain mean (heat ramp, 0 to 10 percent).
    #[choice(text = "controls-resolve_difference")]
    ResolveDifference,
    /// The angle between O3DE's terrain vertex normal (per-axis, 8-bit) and
    /// the exact one, on the terrain (heat ramp, 0 to 15 degrees).
    #[choice(text = "controls-terrain_normal_error")]
    TerrainNormalError,
}

pub fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

/// SurfaceData_StandardPBR after CalculateRoughnessA and SetAlbedoAndSpecularF0.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub position: Vec3,
    pub normal: Vec3,
    pub base_color: Vec3,
    pub metallic: f32,
    pub roughness_linear: f32,
    pub roughness_a: f32,
    pub roughness_a2: f32,
    pub albedo: Vec3,
    pub specular_f0: Vec3,
    /// diffuseAmbientOcclusion and specularOcclusion: 1 without occlusion maps.
    pub diffuse_ao: f32,
    pub specular_occlusion: f32,
    /// ClearCoatSurfaceData, when the material's clearCoat.enable is on.
    pub clear_coat: Option<ClearCoat>,
    /// GetVertexNormal(), and TransmissionSurfaceData when o_transmission_mode is not None.
    pub vertex_normal: Vec3,
    pub transmission: Option<super::transmission::Transmission>,
}

/// ClearCoatSurfaceData (Surfaces/ClearCoatSurfaceData.azsli).
#[derive(Clone, Copy, Debug)]
pub struct ClearCoat {
    pub factor: f32,
    /// Linear roughness of the coat alone.
    pub roughness: f32,
    pub normal: Vec3,
}

/// ApplyClearCoatToSpecularF0 (MaterialUtils.azsli; Filament's base-layer change).
pub fn apply_clear_coat_to_specular_f0(specular_f0: Vec3, factor: f32) -> Vec3 {
    // The F0 seen through a coat of IOR 1.5: from F0 to the index ratio and back, blended in by the coat.
    let root = specular_f0.map(f32::sqrt);
    let f0 = (Vec3::ONE - 5.0 * root) / (Vec3::splat(5.0) - root);
    mix(specular_f0, f0 * f0, factor)
}

/// ClearCoatGGX (Brdf.azsli), with Kelemen's visibility 0.25 / HdotL^2.
pub fn clear_coat_ggx(n_dot_h: f32, h_dot_l: f32, n_dot_l: f32, roughness_a: f32, f: Vec3) -> Vec3 {
    let d = normal_distribution_ggx(n_dot_h, roughness_a * roughness_a).max(0.0);
    // Kelemen's visibility, 1 / (4 (h.l)^2), for the coat.
    let g = (0.25 / (h_dot_l * h_dot_l).max(1e-4)).max(0.0);
    d * g * f * n_dot_l
}

/// ClearCoatSpecular (Brdf.azsli): the base specular through (1 - Fc), plus the coat's.
pub fn clear_coat_specular(
    dir_to_light: Vec3,
    dir_to_camera: Vec3,
    coat: &ClearCoat,
    specular: Vec3,
) -> Vec3 {
    let half_vector = (dir_to_light + dir_to_camera).normalize();
    let n_dot_h = saturate(coat.normal.dot(half_vector));
    let n_dot_l = saturate(coat.normal.dot(dir_to_light));
    let h_dot_l = saturate(half_vector.dot(dir_to_light));
    let clear_coat_f = fresnel_schlick(h_dot_l, Vec3::splat(0.04)) * coat.factor;
    let roughness = (coat.roughness * coat.roughness).max(0.0005);
    // The base's specular, less what the coat reflects, plus the coat's own lobe.
    specular * (Vec3::ONE - clear_coat_f)
        + clear_coat_ggx(n_dot_h, h_dot_l, n_dot_l, roughness, clear_coat_f)
}

/// CalculateSpecularAA (SpecularAA.azsli; Tokuyoshi and Kaplanyan 2019):
/// roughnessA2 widened by the normal's screen-space derivatives.
pub fn calculate_specular_aa(dndx: Vec3, dndy: Vec3, roughness_a2: f32) -> f32 {
    let screen_variance = 0.25;
    let variance_thresh = 0.18;
    // How fast the normal changes across the pixel widens the GGX lobe, up to a threshold.
    let variance = screen_variance * (dndx.dot(dndx) + dndy.dot(dndy));
    let kernel_roughness_a2 = (2.0 * variance).min(variance_thresh);
    saturate(roughness_a2 + kernel_roughness_a2)
}

impl Surface {
    /// CalculateRoughnessValues' specular AA (when the applySpecularAA
    /// property is on): roughnessA2 widened, then roughnessA and
    /// roughnessLinear recomputed from it.
    pub fn with_specular_aa(mut self, dndx: Vec3, dndy: Vec3) -> Surface {
        self.roughness_a2 = calculate_specular_aa(dndx, dndy, self.roughness_a2);
        self.roughness_a = self.roughness_a2.sqrt();
        self.roughness_linear = self.roughness_a.sqrt();
        self
    }

    pub fn new(
        position: Vec3,
        normal: Vec3,
        base_color: Vec3,
        metallic: f32,
        specular_f0_factor: f32,
        roughness: f32,
    ) -> Surface {
        let roughness_linear = roughness.max(MIN_ROUGHNESS_LINEAR);
        let roughness_a = roughness_linear * roughness_linear;
        let dielectric_specular_f0 = Vec3::splat(MAX_DIELECTRIC_SPECULAR_F0 * specular_f0_factor);
        Surface {
            position,
            normal,
            base_color,
            metallic,
            roughness_linear,
            roughness_a,
            roughness_a2: roughness_a * roughness_a,
            albedo: base_color * (1.0 - metallic),
            specular_f0: mix(dielectric_specular_f0, base_color, metallic),
            diffuse_ao: 1.0,
            specular_occlusion: 1.0,
            clear_coat: None,
            vertex_normal: normal,
            transmission: None,
        }
    }
}

/// LightingData_BasePBR after InitializeLightingData_BasePBR.
#[derive(Clone, Copy, Debug)]
pub struct LightingData {
    pub dir_to_camera: Vec3,
    pub n_dot_v: f32,
    pub brdf: Vec2,
    pub specular_response: Vec3,
    pub diffuse_response: Vec3,
    pub multi_scatter_compensation: Vec3,
    pub diffuse_lighting: Vec3,
    pub specular_lighting: Vec3,
    pub translucent_back_lighting: Vec3,
}

impl LightingData {
    pub fn new(
        s: &Surface,
        view_position: Vec3,
        multiscatter: bool,
        map: &BrdfMap,
    ) -> LightingData {
        let dir_to_camera = (view_position - s.position).normalize();
        let n_dot_v = saturate(s.normal.dot(dir_to_camera));
        let brdf = map.sample(Vec2::new(n_dot_v, 1.0 - s.roughness_linear));
        let specular_response =
            fresnel_schlick_with_roughness(n_dot_v, s.specular_f0, s.roughness_linear);
        // InitializeLightingData_StandardPBR: the coat (IOR 1.5, F0 0.04) takes its share.
        let coat = s.clear_coat.map_or(Vec3::ONE, |c| {
            Vec3::ONE
                - fresnel_schlick_with_roughness(n_dot_v, Vec3::splat(0.04), c.roughness) * c.factor
        });
        LightingData {
            dir_to_camera,
            n_dot_v,
            brdf,
            specular_response,
            diffuse_response: (Vec3::ONE - specular_response) * coat,
            multi_scatter_compensation: multi_scatter_compensation(
                s.specular_f0,
                brdf,
                multiscatter,
            ),
            diffuse_lighting: Vec3::ZERO,
            specular_lighting: Vec3::ZERO,
            translucent_back_lighting: Vec3::ZERO,
        }
    }
}

/// SimplePointLight (Lights/LightStructures.azsli), as the feature processor fills it.
#[derive(Clone, Copy, Debug)]
pub struct PointLight {
    pub position: Vec3,
    pub inv_attenuation_radius_squared: f32,
    pub rgb_intensity_candelas: Vec3,
    /// m_lightingChannelMask: the lighting channels it lights.
    pub lighting_channel_mask: u32,
}

/// The editor's lighting-channel default for lights and meshes: all five
/// channels (LightingChannelConfiguration).
pub const ALL_LIGHTING_CHANNELS: u32 = 0x1F;

impl PointLight {
    pub fn attenuation_radius(&self) -> f32 {
        1.0 / self.inv_attenuation_radius_squared.sqrt()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PointLightSample {
    pub dir_to_light: Vec3,
    pub distance_squared: f32,
    pub falloff: f32,
    pub radius_attenuation: f32,
    pub intensity: Vec3,
}

/// SimplePointLightUtil::Init and the first half of Apply.
pub fn simple_point_light(light: &PointLight, surface_position: Vec3) -> PointLightSample {
    let pos_to_light = light.position - surface_position;
    let distance_squared = pos_to_light.dot(pos_to_light);
    // A smooth window to zero at the radius, times inverse-square (never closer than a millimetre).
    let falloff = distance_squared * light.inv_attenuation_radius_squared;
    let mut radius_attenuation = 1.0 - falloff * falloff;
    radius_attenuation *= radius_attenuation;
    PointLightSample {
        dir_to_light: pos_to_light.normalize(),
        distance_squared,
        falloff,
        radius_attenuation,
        intensity: light.rgb_intensity_candelas / (0.001f32 * 0.001).max(distance_squared)
            * radius_attenuation,
    }
}

/// The diffuse model (gShading.diffuseModel): a choice (`render-lab values`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, lab::Choice, serde::Serialize, serde::Deserialize)]
#[choice(package = "o3de_lighting")]
#[serde(rename_all = "camelCase")]
pub enum DiffuseModel {
    /// DiffuseLambertian, which StandardPBR uses.
    #[choice(label = "DiffuseLambertian")]
    Lambertian,
    /// NormalizedDisneyDiffuse, which StandardPBR does not call (EnhancedPBR does
    /// with subsurface scattering on, Skin always).
    #[choice(label = "NormalizedDisneyDiffuse")]
    NormalizedDisney,
}

/// GetDiffuseLighting_StandardPBR and GetSpecularLighting_StandardPBR for one light.
pub fn apply_light(
    s: &Surface,
    l: &mut LightingData,
    intensity: Vec3,
    dir_to_light: Vec3,
    model: DiffuseModel,
) {
    l.diffuse_lighting += diffuse_light(s, l, intensity, dir_to_light, model);
    l.specular_lighting += specular_light(s, l, intensity, dir_to_light);
}

/// GetDiffuseLighting_StandardPBR (and _EnhancedPBR without subsurface scattering).
pub fn diffuse_light(
    s: &Surface,
    l: &LightingData,
    intensity: Vec3,
    dir_to_light: Vec3,
    model: DiffuseModel,
) -> Vec3 {
    let mut diffuse = match model {
        DiffuseModel::Lambertian => {
            diffuse_lambertian(s.albedo, s.normal, dir_to_light, l.diffuse_response)
        }
        DiffuseModel::NormalizedDisney => normalized_disney_diffuse(
            s.albedo,
            s.normal,
            l.dir_to_camera,
            dir_to_light,
            s.roughness_linear,
        ),
    };
    if let (Some(c), DiffuseModel::Lambertian) = (s.clear_coat, model) {
        // The coat's Fresnel at the light's half vector, again.
        let h_dot_v = saturate(
            (dir_to_light + l.dir_to_camera)
                .normalize()
                .dot(l.dir_to_camera),
        );
        diffuse *= Vec3::ONE - fresnel_schlick(h_dot_v, Vec3::splat(0.04)) * c.factor;
    }
    diffuse * intensity
}

/// GetSpecularLighting_StandardPBR (and _EnhancedPBR without anisotropy).
pub fn specular_light(s: &Surface, l: &LightingData, intensity: Vec3, dir_to_light: Vec3) -> Vec3 {
    let mut specular = specular_ggx(
        l.dir_to_camera,
        dir_to_light,
        s.normal,
        s.specular_f0,
        l.n_dot_v,
        s.roughness_a2,
        l.multi_scatter_compensation,
    );
    if let Some(c) = &s.clear_coat {
        // A coat dims the base's lobe by its Fresnel and adds its own.
        specular = clear_coat_specular(dir_to_light, l.dir_to_camera, c, specular);
    }
    specular * intensity
}

/// ApplyIBL's specular in the forward pass, which clear coat switches on:
/// the global cubemap through the BRDF texture and the compensation, then the
/// coat's own IBL and the base layer through (1 - Fc)^2, times the exposure.
pub fn forward_ibl_specular(
    s: &Surface,
    l: &LightingData,
    exposure_stops: f32,
    map: &BrdfMap,
    reflections: &Reflections,
) -> Vec3 {
    let probe = reflections.probe;
    let mut specular = ibl_specular(
        s.position,
        s.normal,
        s.specular_f0,
        s.roughness_linear,
        l.dir_to_camera,
        l.brdf,
        reflections,
    ) * l.multi_scatter_compensation;
    if let Some(c) = s.clear_coat.filter(|c| c.factor > 0.0) {
        // A coat: the base's reflection passes through it twice, and the coat's own reflection is added.
        let n_dot_v = saturate(c.normal.dot(l.dir_to_camera)).max(0.01);
        let brdf = map.sample(Vec2::new(n_dot_v, 1.0 - c.roughness));
        let coat = ibl_specular(
            s.position,
            c.normal,
            Vec3::splat(0.04),
            c.roughness,
            l.dir_to_camera,
            brdf,
            reflections,
        ) * c.factor;
        let response =
            fresnel_schlick_with_roughness(n_dot_v, Vec3::splat(0.04), c.roughness) * c.factor;
        specular = specular * (Vec3::ONE - response) * (Vec3::ONE - response) + coat;
    }
    // A probe's exposure replaces the skylight's.
    specular * 2.0f32.powf(probe.map_or(exposure_stops, |p| p.exposure))
}

/// Where image-based light comes from: the global cubemaps (the
/// skylight's), and the mesh's reflection probe if it has one.
#[derive(Clone, Copy)]
pub struct Reflections<'a> {
    pub cubes: &'a super::ibl::Ibl,
    pub probe: Option<&'a super::reflections::Probe>,
}

/// GetIblSpecular: the global cubemap, blended toward the mesh's probe by its
/// inner/outer weight, with parallax correction when the probe has it.
pub fn ibl_specular(
    position: Vec3,
    normal: Vec3,
    specular_f0: Vec3,
    roughness: f32,
    dir_to_camera: Vec3,
    brdf: Vec2,
    reflections: &Reflections,
) -> Vec3 {
    let Reflections { cubes, probe } = *reflections;
    let reflect_dir = lab::scene::reflect(-dir_to_camera, normal);
    // The split sum: the prefiltered cubemap at the roughness's mip, times F0's scale and bias.
    let split = specular_f0 * brdf.x + Vec3::splat(brdf.y);
    let global = cubes.sample_specular(reflect_dir, roughness * 5.0) * split;
    let Some(p) = probe else { return global };
    // Inside a probe: its cubemap along the (parallax-corrected) reflection, blended in toward its inner box.
    let dir = if p.parallax {
        p.parallax_correction(position, reflect_dir)
    } else {
        reflect_dir
    };
    let local = super::reflections::sample_probe(p, dir, roughness * 5.0) * split;
    let blend = if p.contains(p.inner_half, position) {
        1.0
    } else {
        p.lerp_inner_outer(position)
    };
    global.lerp(local, blend)
}
