//! Whole pixels: a pixel's material and shading, its image-based lighting, the encodings it writes, `pixel` itself, and the MSAA resolve.
//!
//! Ported from the Open 3D Engine, Copyright Contributors to the Open 3D Engine
//! Project, used under the MIT License (THIRD_PARTY.md).

use super::*;

/// A material beyond what ObjectData holds (base colour, roughness).
#[derive(Clone, Copy, Debug, Default)]
pub struct Material {
    pub metallic: f32,
    pub specular_f0_factor: f32,
    /// The diffuse and specular occlusion factors when the material has the
    /// occlusion map (maps.rs), as `diffuseOcclusion.factor` and
    /// `specularOcclusion.factor`; none without it.
    pub diffuse_occlusion: Option<f32>,
    pub specular_occlusion: Option<f32>,
    /// clearCoat.factor and clearCoat.roughness when clearCoat.enable is on.
    pub clear_coat: Option<(f32, f32)>,
    /// The mesh's lighting-channel mask.
    pub lighting_channels: u32,
    /// EnhancedPBR's transmission, when its mode is not None.
    pub transmission: Option<super::super::transmission::Transmission>,
    /// The reflection probe forward-pass IBL uses (an index into Shading::probes).
    pub forward_probe: Option<usize>,
}

/// The shading the CPU mirror computes with (gShading holds its values and
/// what demos::shader_data derives from them; gShadingFrame the rest).
#[derive(Clone, Debug)]
pub struct Shading {
    /// The light the readout and views describe (light 0 of the frame's list).
    pub light: PointLight,
    pub light_on: bool,
    /// More simple point lights (the light-culling demonstration's).
    pub extra_lights: Vec<PointLight>,
    pub view: ViewMode,
    pub multiscatter: bool,
    pub diffuse_model: DiffuseModel,
    /// The object whose point the readout inspects.
    pub inspected: u32,
    /// Image-based lighting (the full-screen passes), its exposure in stops,
    /// and whether the forward targets quantize to 8 bits.
    pub ibl: bool,
    pub ibl_exposure: f32,
    pub quantize: bool,
    /// CalculateRoughnessValues' specular anti-aliasing (the material's applySpecularAA, true by default).
    pub specular_aa: bool,
    pub materials: [Material; 12],
    /// The view's decals (DecalTextureArrayFeatureProcessor's buffer).
    pub decals: Vec<super::super::decals::Decal>,
    /// O3DE point lights (sphere area lights), for transmission.
    pub sphere_lights: Vec<super::super::transmission::SphereLight>,
    /// Reflection probes, in the feature processor's order.
    pub probes: Vec<super::super::reflections::Probe>,
}

impl Shading {
    /// The per-object material records of gShadingFrame (from FRAME_MATERIALS):
    /// the clear coat's factor (-1 without it) and roughness.
    pub fn frame_materials(&self) -> Vec<[f32; 4]> {
        self.materials
            .iter()
            .map(|m| {
                // Each material's coat (factor -1 for none), lighting channels, and forward probe (-1 for none).
                let (factor, roughness) = m.clear_coat.unwrap_or((-1.0, 0.0));
                [
                    factor,
                    roughness,
                    m.lighting_channels as f32,
                    m.forward_probe.map_or(-1.0, |i| i as f32),
                ]
            })
            .collect()
    }

    /// Every simple point light, as the frame's list holds them: light 0 (off
    /// when `light_on` is false), then the extra ones.
    pub fn lights(&self) -> Vec<PointLight> {
        let main = PointLight {
            // The main light, at zero when it is off, then the extra lights.
            rgb_intensity_candelas: self.light.rgb_intensity_candelas
                * if self.light_on {
                    1.0
                } else {
                    0.0
                },
            ..self.light
        };
        std::iter::once(main)
            .chain(self.extra_lights.iter().copied())
            .collect()
    }

    /// The frame's simple point light records (gShadingFrame from FRAME_LIGHTS):
    /// the count, then (m_position, m_invAttenuationRadiusSquared),
    /// (m_rgbIntensityCandelas, m_lightingChannelMask) per light.
    pub fn frame_lights(&self) -> Vec<[f32; 4]> {
        let lights = self.lights();
        // The count, then two vec4s a light: position and radius, intensity and channels.
        let mut out = vec![[lights.len() as f32, 0.0, 0.0, 0.0]];
        for l in &lights {
            out.push(
                l.position
                    .extend(l.inv_attenuation_radius_squared)
                    .to_array(),
            );
            out.push(
                l.rgb_intensity_candelas
                    .extend(l.lighting_channel_mask as f32)
                    .to_array(),
            );
        }
        out
    }

    pub fn material(&self, object: u32) -> Material {
        self.materials[(object as usize).min(self.materials.len() - 1)]
    }
}

/// One pixel, as o3dePixel computes it.
#[derive(Clone, Copy, Debug)]
pub struct Pixel {
    pub color: Vec3,
    pub surface: Surface,
    pub lighting: LightingData,
    pub light: PointLightSample,
    pub terms: GgxTerms,
    /// What the full-screen IBL passes add (computed even when they are off).
    pub ibl: Ibl,
}

impl Pixel {
    /// The point light's diffuse lighting.
    pub fn diffuse(&self) -> Vec3 {
        self.lighting.diffuse_lighting
    }

    pub fn specular(&self) -> Vec3 {
        self.lighting.specular_lighting
    }
}

/// What the full-screen IBL passes compute for a pixel (o3deIbl in the shader).
#[derive(Clone, Copy, Debug)]
pub struct Ibl {
    /// The forward pass's outputs, as the passes read them back.
    pub albedo: Vec3,
    pub specular_f0: Vec3,
    pub roughness: f32,
    /// DiffuseGlobalFullscreen.
    pub irradiance: Vec3,
    pub diffuse: Vec3,
    /// ReflectionGlobalFullscreen.
    pub reflect_dir: Vec3,
    pub mip: f32,
    pub prefiltered: Vec3,
    pub n_dot_v: f32,
    pub brdf: Vec2,
    pub compensation: Vec3,
    /// What ReflectionComposite adds (the global pass and the probes).
    pub specular: Vec3,
    /// The reflection passes at the point (stencil, blend weight, global weight).
    pub reflection: super::super::reflections::ReflectionSample,
}

/// What an R8G8B8A8_UNORM target stores. Ties round to even, as WGSL's
/// round() does (a GPU's conversion need only round to nearest).
pub fn unorm8(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * 255.0).round_ties_even() / 255.0
}

/// Math.azsli EncodeNormalSignedOctahedron: the normal over its L1 length
/// (onto the octahedron |x| + |y| + |z| = 1), its x and y turned 45 degrees
/// and moved into 0..1, and z reduced to its sign (saturate(z * FLT_MAX)).
pub fn encode_normal_signed_octahedron(normal: Vec3) -> Vec3 {
    // Onto the octahedron, then x and y rotated 45 degrees into [0, 1], the hemisphere in z.
    let n = normal / (normal.x.abs() + normal.y.abs() + normal.z.abs());
    let y = n.y * 0.5 + 0.5;
    Vec3::new(
        n.x * 0.5 + y,
        n.x * -0.5 + y,
        if n.z > 0.0 {
            1.0
        } else {
            0.0
        },
    )
}

/// Math.azsli EncodeUnorm2BitFlags: (flag1 + 2 flag2) / 3, two flags in
/// one channel of two bits (RGB10A2's alpha).
pub fn encode_unorm_2bit_flags(flag1: bool, flag2: bool) -> f32 {
    (flag1 as u32 as f32 + 2.0 * flag2 as u32 as f32) / 3.0
}

/// DiffuseGlobalFullscreen and ReflectionGlobalFullscreen for one pixel.
pub fn ibl(
    s: &Surface,
    l: &LightingData,
    eye: Vec3,
    shading: &Shading,
    map: &BrdfMap,
    cubes: &super::super::ibl::Ibl,
) -> Ibl {
    // The forward pass's albedo target: albedo times the diffuse response and
    // diffuse AO, specular occlusion in alpha.
    let mut albedo = s.albedo * l.diffuse_response * s.diffuse_ao;
    let mut specular_occlusion = s.specular_occlusion;
    let mut specular_f0 = s.specular_f0;
    let mut roughness = s.roughness_linear;
    if shading.quantize {
        // The targets are 8-bit: what the full-screen passes read is quantized.
        albedo = albedo.map(unorm8);
        specular_occlusion = unorm8(specular_occlusion);
        specular_f0 = specular_f0.map(unorm8);
        roughness = unorm8(roughness);
    }
    let exposure = 2.0f32.powf(shading.ibl_exposure);
    let irradiance = cubes.sample_diffuse(s.normal);
    let dir_to_camera = (eye - s.position).normalize();
    let reflect_dir = lab::scene::reflect(-dir_to_camera, s.normal);
    let mip = roughness * 5.0;
    let prefiltered = cubes.sample_specular(reflect_dir, mip);
    let n_dot_v = saturate(s.normal.dot(dir_to_camera)).max(0.01);
    let brdf = map.sample(Vec2::new(saturate(n_dot_v), 1.0 - roughness));
    let compensation = multi_scatter_compensation(specular_f0, brdf, shading.multiscatter);
    // The reflection passes at this point; the forward pass's stencil keeps
    // forward-IBL (clear coat) materials out of them.
    let stencil = if s.clear_coat.is_some() {
        0
    } else {
        super::super::reflections::STENCIL_USE_IBL_SPECULAR_PASS
    } | super::super::reflections::STENCIL_USE_DIFFUSE_GI_PASS;
    let input = super::super::reflections::ReflectionInputs {
        position: s.position,
        normal: s.normal,
        enable_ibl: shading.ibl,
        multiscatter: shading.multiscatter,
        specular_f0,
        roughness,
        specular_occlusion,
        stencil,
    };
    let reflection = super::super::reflections::reflection_sample(
        &shading.probes,
        &input,
        eye,
        shading.ibl_exposure,
        map,
    );
    Ibl {
        albedo,
        specular_f0,
        roughness,
        irradiance,
        diffuse: albedo * irradiance * exposure,
        reflect_dir,
        mip,
        prefiltered,
        n_dot_v,
        brdf,
        compensation,
        specular: reflection.composited,
        reflection,
    }
}

/// The inverse of the lab's tonemapper (untonemap in the shader).
pub fn untonemap(display: Vec3, exposure: f32) -> Vec3 {
    let channel = |c: f32| {
        // From sRGB to linear, then the ACES fit solved backwards for its input.
        let lin = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
        let y = lin.clamp(0.0, 0.98);
        let (a, b, cc) = (2.43 * y - 2.51, 0.59 * y - 0.03, 0.14 * y);
        (-b - (b * b - 4.0 * a * cc).max(0.0).sqrt()) / (2.0 * a)
    };
    Vec3::new(channel(display.x), channel(display.y), channel(display.z)) / exposure
}

/// The shader's dark-blue to yellow ramp.
pub fn heat(v: f32) -> Vec3 {
    let t = saturate(v);
    let (c0, c1, c2) = (
        Vec3::new(0.05, 0.08, 0.30),
        Vec3::new(0.10, 0.55, 0.65),
        Vec3::new(0.98, 0.90, 0.35),
    );
    // Dark blue to teal over the lower half, teal to yellow over the upper.
    if t < 0.5 {
        mix(c0, c1, t * 2.0)
    } else {
        mix(c1, c2, (t - 0.5) * 2.0)
    }
}

/// A pixel to shade: on `objects[object]` at `p` with normal `n`, which
/// changes by `derivatives` (ddx_fine, ddy_fine) to the next pixel across
/// and down.
#[derive(Clone, Copy, Debug)]
pub struct Fragment {
    pub object: u32,
    pub p: Vec3,
    pub n: Vec3,
    pub derivatives: [Vec3; 2],
}

impl Fragment {
    /// A pixel whose normal does not change to its neighbours' (no specular AA).
    pub fn at(object: u32, p: Vec3, n: Vec3) -> Fragment {
        Fragment {
            object,
            p,
            n,
            derivatives: [Vec3::ZERO; 2],
        }
    }
}

/// The surface o3dePixel shades at `fragment` of object `o`: its material's inputs, specular AA, the occlusion
/// maps on the sphere's UVs, clear coat (GetClearCoatInputs without maps, then ApplyClearCoatToSpecularF0), and
/// transmission.
fn pixel_surface(shading: &Shading, o: &ObjectData, fragment: &Fragment) -> Surface {
    let Fragment {
        object,
        p,
        n,
        derivatives,
    } = *fragment;
    let material = shading.material(object);
    let [r, g, b, roughness] = o.albedo_roughness;
    let mut s = Surface::new(
        p,
        n,
        Vec3::new(r, g, b),
        material.metallic,
        material.specular_f0_factor,
        roughness,
    );
    if shading.specular_aa {
        s = s.with_specular_aa(derivatives[0], derivatives[1]);
    }
    // The occlusion maps, on the sphere's UVs.
    if material.diffuse_occlusion.is_some() || material.specular_occlusion.is_some() {
        let local = glam::Mat4::from_cols_array_2d(&o.world_to_local).transform_point3(p)
            - Vec3::from(o.local_center);
        let uv = super::super::maps::sphere_uv(local);
        s.diffuse_ao = super::super::maps::occlusion_input(uv, material.diffuse_occlusion);
        s.specular_occlusion = super::super::maps::occlusion_input(uv, material.specular_occlusion);
    }
    // GetClearCoatInputs without maps, then ApplyClearCoatToSpecularF0.
    if let Some((factor, roughness)) = material.clear_coat {
        s.clear_coat = Some(ClearCoat {
            factor,
            roughness: roughness.max(1e-3),
            normal: s.normal,
        });
        s.specular_f0 = apply_clear_coat_to_specular_f0(s.specular_f0, factor);
    }
    s.transmission = material.transmission;
    s
}

/// The lights of the forward pass on surface `s` at `p`, into `l`: ApplySimplePointLight for each light of the
/// channels `channels`, then ApplyPointLights for the sphere lights.
fn apply_pixel_lights(
    shading: &Shading,
    channels: u32,
    (s, l): (&Surface, &mut LightingData),
    p: Vec3,
) {
    // ApplySimplePointLight for each light, in index order: other lighting
    // channels and lights at or beyond their radius are skipped.
    for light in shading.lights() {
        if light.lighting_channel_mask & channels == 0 {
            continue;
        }
        let sample = simple_point_light(&light, p);
        if sample.falloff < 1.0 {
            apply_light(
                s,
                l,
                sample.intensity,
                sample.dir_to_light,
                shading.diffuse_model,
            );
        }
    }
    // ApplyPointLights, after the punctual lights.
    for light in &shading.sphere_lights {
        super::super::transmission::apply_sphere_light(
            light,
            channels,
            s,
            l,
            shading.diffuse_model,
        );
    }
}

/// o3dePixel: the forward pass for one pixel (`fragment`), seen from `eye`.
pub fn pixel(
    shading: &Shading,
    objects: &[ObjectData],
    fragment: &Fragment,
    eye: Vec3,
    exposure: f32,
    map: &BrdfMap,
) -> Pixel {
    let Fragment { object, p, n, .. } = *fragment;
    let o = &objects[object as usize];
    let material = shading.material(object);
    let mut s = pixel_surface(shading, o, fragment);
    // EvaluateLighting_ForwardPass takes the surface by value (O3DE 26.05):
    // InitializeLightingData first, on the surface before its decals, which
    // is also what the targets hold for the full-screen passes; the decals
    // then change the copy the lights see.
    let written = s;
    let mut l = LightingData::new(&written, eye, shading.multiscatter, map);
    // ApplyDecals_ForwardPass: every decal, in the tile lists' order (a decal
    // culled from the tile cannot contain the point).
    for i in super::super::decals::sorted(&shading.decals) {
        super::super::decals::apply_decal(&shading.decals[i], &mut s, n);
    }
    apply_pixel_lights(shading, material.lighting_channels, (&s, &mut l), p);
    // The main light's terms, for the views that show them.
    let sample = simple_point_light(&shading.lights()[0], p);
    // Image-based lighting in the forward pass, for clear coat.
    if s.clear_coat.is_some() && shading.ibl {
        let probe = material.forward_probe.map(|i| &shading.probes[i]);
        l.specular_lighting += forward_ibl_specular(
            &s,
            &l,
            shading.ibl_exposure,
            map,
            &Reflections {
                cubes: super::super::ibl::Ibl::get(),
                probe,
            },
        );
    }
    // LightingData_BasePBR::FinalizeLighting.
    l.specular_lighting *= s.specular_occlusion;
    l.diffuse_lighting *= s.diffuse_ao;
    // Transmitted light, after the occlusion.
    if let Some(t) = &s.transmission {
        l.diffuse_lighting += l.translucent_back_lighting * t.tint;
    }
    let terms = ggx_terms(
        l.dir_to_camera,
        sample.dir_to_light,
        s.normal,
        s.specular_f0,
        l.n_dot_v,
        s.roughness_a2,
    );
    // The full-screen passes read the targets: the surface before its decals.
    let ibl = ibl(
        &written,
        &l,
        eye,
        shading,
        map,
        super::super::ibl::Ibl::get(),
    );
    let ibl_on = if shading.ibl {
        1.0
    } else {
        0.0
    };
    let emissive = Vec3::new(o.emissive[0], o.emissive[1], o.emissive[2]) * o.emissive[3];
    let shown = |c: Vec3| untonemap(c.clamp(Vec3::ZERO, Vec3::ONE), exposure);
    let color = match shading.view {
        ViewMode::Diffuse => l.diffuse_lighting,
        ViewMode::Specular => l.specular_lighting,
        // Term views map their value onto the heat ramp, undoing the tone map so it shows as drawn.
        ViewMode::D => untonemap(heat(terms.d / (terms.d + 1.0)), exposure),
        ViewMode::G => untonemap(heat(terms.g * 4.0 * terms.n_dot_l * l.n_dot_v), exposure),
        ViewMode::F => shown(terms.f),
        ViewMode::Multiscatter => {
            untonemap(heat((l.multi_scatter_compensation.y - 1.0) / 0.6), exposure)
        }
        ViewMode::DiffuseResponse => shown(l.diffuse_response),
        ViewMode::Ndotl => untonemap(heat(terms.n_dot_l), exposure),
        ViewMode::Attenuation => untonemap(
            heat(if sample.falloff < 1.0 {
                sample.radius_attenuation
            } else {
                0.0
            }),
            exposure,
        ),
        ViewMode::IblDiffuse => ibl.diffuse,
        ViewMode::IblSpecular => ibl.specular,
        // The CPU mirror has no tiles, like the verification kernels.
        ViewMode::LightCount => untonemap(heat(0.0), exposure),
        ViewMode::ProbeStencil => untonemap(
            super::super::reflections::stencil_color(
                ibl.reflection.stencil & super::super::reflections::STENCIL_REFLECTION_MASK,
            ),
            exposure,
        ),
        ViewMode::ProbeWeight => untonemap(heat(ibl.reflection.blend_weight / 2.0), exposure),
        // The reflection passes test the IBL flag themselves; SSAO and the resolve are screen space.
        // The terrain's normals are the GPU's alone (the kernels have no terrain): every other surface is dark.
        ViewMode::TerrainNormalError => untonemap(Vec3::new(0.02, 0.03, 0.08), exposure),
        ViewMode::Final | ViewMode::Ssao | ViewMode::ResolveDifference => {
            l.diffuse_lighting
                + l.specular_lighting
                + ibl.diffuse * ibl_on
                + ibl.specular
                + emissive
        }
    };
    Pixel {
        color,
        surface: written,
        lighting: l,
        light: sample,
        terms,
        ibl,
    }
}

/// MSAAResolveCustom's luminance (CalcLuminance).
pub fn resolve_luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.299, 0.587, 0.114))
}

/// MSAAResolveCustom MainPS for one pixel, as MSAAResolveSpecularPass runs it:
/// each sample scaled down to at most `contrast` times the brightest
/// luminance of the diagonal neighbours' samples, then the mean taken in the
/// log domain (LOG_TONEMAPPING_STRATEGY).
pub fn msaa_resolve_custom(samples: &[Vec3], brightest_neighbor: f32, contrast: f32) -> Vec3 {
    let sum: Vec3 = samples
        .iter()
        .map(|&s| {
            let factor = contrast * brightest_neighbor / resolve_luminance(s);
            (s * 1.0f32.min(factor)).to_array().map(f32::ln).into()
        })
        .fold(Vec3::ZERO, |a, b: Vec3| a + b);
    (sum / samples.len() as f32).to_array().map(f32::exp).into()
}
