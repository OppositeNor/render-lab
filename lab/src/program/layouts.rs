//! A program's bind group layouts and pipelines: each pass's groups and pipeline, and the scene pass's group 3.

use super::*;

pub(super) fn view_dimension(kind: ImageKind) -> wgpu::TextureViewDimension {
    match kind {
        ImageKind::D2 => wgpu::TextureViewDimension::D2,
        ImageKind::D2Array => wgpu::TextureViewDimension::D2Array,
        ImageKind::D3 => wgpu::TextureViewDimension::D3,
    }
}

/// One of the frame's textures a program pass may read (`ProgramUse`): its
/// format and whether it is multisampled; None for a program's own resource.
pub fn external(shading: &SceneShading, name: &str) -> Option<(wgpu::TextureFormat, bool)> {
    let program = shading.program?;
    if program.images.iter().any(|i| i.name == name)
        || program.buffers.iter().any(|b| b.name == name)
    {
        return None;
    }
    match name {
        "depth" => Some((crate::gpu::DEPTH_FORMAT, true)),
        "hdr" => Some((crate::gpu::HDR_FORMAT, false)),
        _ => shading
            .targets
            .iter()
            .find(|t| t.name == name)
            .map(|t| (t.format, shading.attachment(t.name))),
    }
}

/// Whether a program's groups wait for the frame's textures (`ProgramRuntime::bind`):
/// it has images the size of the view, or uses the frame's textures.
pub(super) fn needs_bind(shading: &SceneShading, program: &ShadingProgram) -> bool {
    program.images.iter().any(|i| i.viewport > 0)
        || program
            .passes
            .iter()
            .flat_map(|p| p.uses.iter())
            .any(|u| external(shading, u.resource).is_some())
}

/// An image's mip levels at `size`.
pub(super) fn levels(i: &ProgramImage, size: [u32; 3]) -> u32 {
    let largest = if i.kind == ImageKind::D3 {
        size[0].max(size[1]).max(size[2])
    } else {
        size[0].max(size[1])
    };
    i.mips.max(1).min(32 - largest.max(1).leading_zeros())
}

/// An image's size for a view of `viewport` pixels.
#[allow(clippy::manual_checked_ops)] // a fixed size or a fraction of the view, not a failed division
pub(super) fn image_size(i: &ProgramImage, viewport: [u32; 2]) -> [u32; 3] {
    if i.viewport == 0 {
        [i.size[0], i.size[1], i.size[2].max(1)]
    } else {
        [
            (viewport[0] / i.viewport).max(1),
            (viewport[1] / i.viewport).max(1),
            i.size[2].max(1),
        ]
    }
}

/// A frame texture's binding: loaded, never filtered, the depth as depth and other floats unfilterable.
fn frame_binding(
    format: wgpu::TextureFormat,
    multisampled: bool,
    u: &ProgramUse,
) -> (wgpu::BindingType, Option<NonZeroU32>) {
    // A frame texture is loaded, never filtered: the depth as depth, other floats as unfilterable.
    let sample_type = if format == crate::gpu::DEPTH_FORMAT {
        wgpu::TextureSampleType::Depth
    } else {
        match format.sample_type(None, None) {
            Some(wgpu::TextureSampleType::Float { .. }) | None => {
                wgpu::TextureSampleType::Float { filterable: false }
            }
            Some(t) => t,
        }
    };
    assert!(
        u.access == Access::Load,
        "a program reads the frame's `{}` with Load, not {:?}",
        u.resource,
        u.access
    );
    (
        wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled,
        },
        None,
    )
}

fn binding_type(
    shading: &SceneShading,
    program: &ShadingProgram,
    u: &ProgramUse,
) -> (wgpu::BindingType, Option<NonZeroU32>) {
    if u.access == Access::Acceleration {
        // The scene's TLAS (src/ray_tracing.rs), which the program's runtime keeps.
        return (
            wgpu::BindingType::AccelerationStructure {
                vertex_return: false,
            },
            None,
        );
    }
    if let Some((format, multisampled)) = external(shading, u.resource) {
        return frame_binding(format, multisampled, u);
    }
    if let Some(image) = program.images.iter().find(|i| i.name == u.resource) {
        // A program image binds as a texture to sample or load, or as storage; `All` binds every one as an array.
        let view_dimension = view_dimension(image.kind);
        let count =
            (u.which == Which::All).then(|| NonZeroU32::new(image.count.max(1)).expect("a count"));
        let storage = |access| {
            (
                wgpu::BindingType::StorageTexture {
                    access,
                    format: image.format,
                    view_dimension,
                },
                count,
            )
        };
        return match u.access {
            Access::Sampled => (
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension,
                    multisampled: false,
                },
                count,
            ),
            Access::Load => {
                let sample_type = match image.format.sample_type(None, None) {
                    Some(wgpu::TextureSampleType::Float { .. }) | None => {
                        wgpu::TextureSampleType::Float { filterable: false }
                    }
                    Some(t) => t,
                };
                (
                    wgpu::BindingType::Texture {
                        sample_type,
                        view_dimension,
                        multisampled: false,
                    },
                    count,
                )
            }
            Access::Read => storage(wgpu::StorageTextureAccess::ReadOnly),
            Access::Write => storage(wgpu::StorageTextureAccess::WriteOnly),
            Access::ReadWrite => storage(wgpu::StorageTextureAccess::ReadWrite),
            Access::Atomic => storage(wgpu::StorageTextureAccess::Atomic),
            Access::Uniform | Access::Sampler | Access::Acceleration => {
                panic!("image `{}` used as {:?}", u.resource, u.access)
            }
        };
    }
    if program.buffers.iter().any(|b| b.name == u.resource) {
        let ty = match u.access {
            Access::Uniform => wgpu::BufferBindingType::Uniform,
            Access::Read => wgpu::BufferBindingType::Storage { read_only: true },
            Access::Write | Access::ReadWrite | Access::Atomic => {
                wgpu::BufferBindingType::Storage { read_only: false }
            }
            _ => panic!("buffer `{}` used as {:?}", u.resource, u.access),
        };
        return (
            wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            None,
        );
    }
    (
        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        None,
    )
}

/// Group 3 of a pass or of the scene pass.
fn group_layout(
    device: &wgpu::Device,
    shading: &SceneShading,
    program: &ShadingProgram,
    label: &str,
    uses: &[ProgramUse],
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    let mut entries = Vec::new();
    for u in uses {
        let (ty, count) = binding_type(shading, program, u);
        // A raster pass writes storage from its fragments (vertex stages may not, without a feature).
        let visibility = if u.access.writes() && visibility.contains(wgpu::ShaderStages::FRAGMENT) {
            wgpu::ShaderStages::FRAGMENT
        } else {
            visibility
        };
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: u.binding,
            visibility,
            ty,
            count,
        });
    }
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

/// The scene pass's group 3, for its pipeline layout (`Pipelines::shading`).
pub fn scene_layout(
    device: &wgpu::Device,
    shading: &SceneShading,
    program: &ShadingProgram,
) -> Option<wgpu::BindGroupLayout> {
    // The scene pass and the chain's compute passes (a shading without volumes) bind it.
    (!program.scene_uses.is_empty()).then(|| {
        group_layout(
            device,
            shading,
            program,
            "program (scene)",
            program.scene_uses,
            wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
        )
    })
}

/// Every pass's pipeline, from the shading's module.
pub fn pipelines(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    source: &SceneShading,
    program: &ShadingProgram,
    frame: &wgpu::BindGroupLayout,
    shading: &wgpu::BindGroupLayout,
    scene: Option<wgpu::BindGroupLayout>,
) -> ProgramPipelines {
    let params = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("program parameters"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(64),
            },
            count: None,
        }],
    });
    let passes = program
        .passes
        .iter()
        .map(|pass| {
            let visibility = match pass.kind {
                PassKind::Compute { .. } => wgpu::ShaderStages::COMPUTE,
                PassKind::Raster { .. } => wgpu::ShaderStages::VERTEX_FRAGMENT,
            };
            let group = group_layout(device, source, program, pass.name, pass.uses, visibility);
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(pass.name),
                bind_group_layouts: &[Some(frame), Some(shading), Some(&params), Some(&group)],
                immediate_size: 0,
            });
            let pipeline = match pass.kind {
                PassKind::Compute { entry, .. } => PassPipeline::Compute(
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(pass.name),
                        layout: Some(&layout),
                        module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    }),
                ),
                PassKind::Raster {
                    vertex,
                    fragment,
                    targets,
                    depth,
                } => {
                    let [mesh, objects] = crate::pipelines::mesh_layouts();
                    let colour = raster_targets(program, targets);
                    // The depth test is the scene pass's: reversed, nearer is greater.
                    let depth_stencil = depth.map(|d| wgpu::DepthStencilState {
                        format: format_of(program, d),
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Greater),
                        stencil: Default::default(),
                        bias: Default::default(),
                    });
                    PassPipeline::Raster(device.create_render_pipeline(
                        &wgpu::RenderPipelineDescriptor {
                            label: Some(pass.name),
                            layout: Some(&layout),
                            vertex: wgpu::VertexState {
                                module,
                                entry_point: Some(vertex),
                                compilation_options: Default::default(),
                                buffers: &[Some(mesh), Some(objects)],
                            },
                            primitive: wgpu::PrimitiveState {
                                topology: wgpu::PrimitiveTopology::TriangleList,
                                cull_mode: None,
                                ..Default::default()
                            },
                            depth_stencil,
                            multisample: wgpu::MultisampleState::default(),
                            fragment: Some(wgpu::FragmentState {
                                module,
                                entry_point: Some(fragment),
                                compilation_options: Default::default(),
                                targets: &colour,
                            }),
                            multiview_mask: None,
                            cache: None,
                        },
                    ))
                }
            };
            (pipeline, group)
        })
        .collect();
    ProgramPipelines {
        passes,
        params,
        scene,
    }
}
