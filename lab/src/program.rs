//! A scene shading's program (`ShadingProgram`; the `render-graph` agent skill): the
//! investigation's own images, buffers, and passes, and the commands its plan
//! returns each frame, recorded in order where their passes' nodes are in the
//! frame (`SceneShading::program_runs`). Group 2 of
//! a pass holds the command's 16 words of parameters (binding 0, at a dynamic
//! offset; wgpu keeps dynamic offsets out of a group with binding arrays),
//! group 3 its uses; group 3 of the scene pass holds `scene_uses`.

use crate::investigation::{
    Access, Element, ImageKind, PassKind, ProgramCommand, ProgramFrame, ProgramImage, ProgramPass,
    ProgramUse, SceneShading, ShadingProgram, Which,
};
use std::collections::HashMap;
use std::num::NonZeroU32;
mod layouts;
pub use layouts::*;

/// Bytes between two commands' parameters (a dynamic offset the device accepts).
pub const PARAMS_STRIDE: u64 = 256;
/// The most dispatches and draws one frame's plan may return.
pub const COMMANDS_MAX: u64 = 4096;
/// The run of a plan's commands after its last pass command: recorded right
/// before the scene pass.
pub const BEFORE_SCENE: u32 = u32::MAX;
/// The format of a raster pass's attachment, which it never writes.
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

pub enum PassPipeline {
    Compute(wgpu::ComputePipeline),
    Raster(wgpu::RenderPipeline),
}

pub struct ProgramPipelines {
    /// Each pass's pipeline and its group-3 layout, in `passes` order.
    pub passes: Vec<(PassPipeline, wgpu::BindGroupLayout)>,
    /// Group 2: the command's parameters.
    pub params: wgpu::BindGroupLayout,
    /// Group 3 of the scene pass, when it reads the program.
    pub scene: Option<wgpu::BindGroupLayout>,
}

/// Which of a program's runs to record: `run`, among `runs` (each pass's
/// run: `SceneShading::program_runs`).
#[derive(Clone, Copy)]
pub struct ProgramRun<'a> {
    pub runs: &'a [u32],
    pub run: u32,
}

/// What a program's passes draw with: its pipelines, the frame's and the
/// shading's bind groups, and the scene's meshes.
pub struct ProgramBindings<'a> {
    pub pipelines: &'a ProgramPipelines,
    pub frame: &'a wgpu::BindGroup,
    pub shading: &'a wgpu::BindGroup,
    pub meshes: Meshes<'a>,
}

/// The scene's meshes, as the renderer draws them.
pub struct Meshes<'a> {
    pub vertices: &'a wgpu::Buffer,
    pub objects: &'a wgpu::Buffer,
    pub indices: &'a wgpu::Buffer,
    pub ranges: &'a [std::ops::Range<u32>],
}

/// A program's resources by name, for the inspector.
pub type ProgramHandles = Vec<(&'static str, ProgramHandle)>;

/// A program's resource, for the inspector (cheap handles, cloned).
#[derive(Clone)]
pub enum ProgramHandle {
    Image {
        kind: ImageKind,
        textures: Vec<wgpu::Texture>,
    },
    Buffer(Vec<wgpu::Buffer>),
}

impl ProgramHandle {
    /// Image `index`'s view, as the inspector binds it (a 2D image of an integer format as a one-layer array):
    /// a 2D image's mip `level` alone (clamped to its levels), else the whole image.
    pub fn view(&self, index: u32, level: u32) -> Option<wgpu::TextureView> {
        let ProgramHandle::Image { kind, textures } = self else {
            return None;
        };
        let t = textures.get(index as usize).or(textures.first())?;
        let integer = crate::graph::image_class(t.format()) != 0;
        let dimension = match kind {
            ImageKind::D2 if integer => wgpu::TextureViewDimension::D2Array,
            k => view_dimension(*k),
        };
        let one = matches!(kind, ImageKind::D2) && t.mip_level_count() > 1;
        let base_mip_level = if one {
            level.min(t.mip_level_count() - 1)
        } else {
            0
        };
        Some(t.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(dimension),
            base_mip_level,
            mip_level_count: one.then_some(1),
            ..Default::default()
        }))
    }
}

/// A program's resources, bind groups, plan state, and this frame's commands.
pub struct ProgramRuntime {
    pub source: &'static ShadingProgram,
    shading: &'static SceneShading,
    images: Vec<Vec<wgpu::Texture>>,
    /// Each image's views: every element whole, and element 0's mip levels one by one.
    views: Vec<(Vec<wgpu::TextureView>, Vec<wgpu::TextureView>)>,
    samplers: [wgpu::Sampler; 3],
    /// What the groups were made for (`bind`): the view's size and the frame's textures.
    bound: Option<([u32; 2], usize)>,
    buffers: Vec<Vec<wgpu::Buffer>>,
    params: wgpu::Buffer,
    params_group: wgpu::BindGroup,
    /// Each pass's bind group per instance.
    groups: Vec<Vec<wgpu::BindGroup>>,
    pub scene_group: Option<wgpu::BindGroup>,
    targets: HashMap<[u32; 2], wgpu::TextureView>,
    state: Box<dyn std::any::Any + Send>,
    /// The commands the last plan returned, until they are recorded.
    commands: Vec<ProgramCommand>,
    /// The upload data of those commands, in one buffer, and each upload's offset in it.
    uploads: Option<(wgpu::Buffer, Vec<u64>)>,
    /// The scene's TLAS its passes trace (`resource = "tlas"`), where the device traces rays (src/ray_tracing.rs).
    pub tlas: Option<wgpu::Tlas>,
}

/// Whether a program's passes trace the scene (a use with `access = "acceleration"`).
pub fn traces(program: &ShadingProgram) -> bool {
    program
        .passes
        .iter()
        .flat_map(|p| p.uses.iter())
        .any(|u| u.access == Access::Acceleration)
}

fn usage_of(program: &ShadingProgram, name: &str) -> wgpu::TextureUsages {
    let mut usage = wgpu::TextureUsages::COPY_SRC
        | wgpu::TextureUsages::COPY_DST
        | wgpu::TextureUsages::TEXTURE_BINDING;
    for u in program
        .passes
        .iter()
        .flat_map(|p| p.uses.iter())
        .chain(program.scene_uses)
        .filter(|u| u.resource == name)
    {
        match u.access {
            Access::Read | Access::Write | Access::ReadWrite => {
                usage |= wgpu::TextureUsages::STORAGE_BINDING
            }
            Access::Atomic => {
                usage |= wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::STORAGE_ATOMIC
            }
            _ => {}
        }
    }
    let drawn = program.passes.iter().any(|p| match p.kind {
        PassKind::Raster { targets, depth, .. } => targets.contains(&name) || depth == Some(name),
        PassKind::Compute { .. } => false,
    });
    if drawn {
        // A raster pass draws into it.
        usage |= wgpu::TextureUsages::RENDER_ATTACHMENT;
    }
    usage
}

/// The format of a program's image `name` (the lint checked that it is one).
fn format_of(program: &ShadingProgram, name: &str) -> wgpu::TextureFormat {
    program
        .images
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no program image `{name}`"))
        .format
}

/// A raster pass's colour targets: its images', written whole; with none, the one it never writes.
fn raster_targets(
    program: &ShadingProgram,
    targets: &[&'static str],
) -> Vec<Option<wgpu::ColorTargetState>> {
    if targets.is_empty() {
        return vec![Some(wgpu::ColorTargetState {
            format: TARGET_FORMAT,
            blend: None,
            write_mask: wgpu::ColorWrites::empty(),
        })];
    }
    targets
        .iter()
        .map(|t| {
            Some(wgpu::ColorTargetState {
                format: format_of(program, t),
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        })
        .collect()
}

/// Image `i`'s textures for a view of `viewport` pixels, and their views.
fn make_image(
    device: &wgpu::Device,
    program: &ShadingProgram,
    i: &ProgramImage,
    viewport: [u32; 2],
) -> (
    Vec<wgpu::Texture>,
    (Vec<wgpu::TextureView>, Vec<wgpu::TextureView>),
) {
    let size = image_size(i, viewport);
    let mips = levels(i, size);
    let textures: Vec<wgpu::Texture> = (0..i.count.max(1))
        .map(|_| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(i.name),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: size[2],
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: if i.kind == ImageKind::D3 {
                    wgpu::TextureDimension::D3
                } else {
                    wgpu::TextureDimension::D2
                },
                format: i.format,
                usage: usage_of(program, i.name),
                view_formats: &[],
            })
        })
        .collect();
    let whole = textures
        .iter()
        .map(|t| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(view_dimension(i.kind)),
                ..Default::default()
            })
        })
        .collect();
    let levels = if mips > 1 {
        (0..mips)
            .map(|m| {
                textures[0].create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(view_dimension(i.kind)),
                    base_mip_level: m,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    (textures, (whole, levels))
}

impl ProgramRuntime {
    pub fn new(
        device: &wgpu::Device,
        shading: &'static SceneShading,
        program: &'static ShadingProgram,
        pipelines: &ProgramPipelines,
    ) -> ProgramRuntime {
        let (images, views): (Vec<Vec<wgpu::Texture>>, Vec<_>) = program
            .images
            .iter()
            .map(|i| make_image(device, program, i, [1, 1]))
            .unzip();
        let buffers: Vec<Vec<wgpu::Buffer>> = program
            .buffers
            .iter()
            .map(|b| {
                let mut usage = wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST;
                if b.indirect {
                    usage |= wgpu::BufferUsages::INDIRECT;
                }
                if program
                    .passes
                    .iter()
                    .flat_map(|p| p.uses.iter())
                    .any(|u| u.resource == b.name && u.access == Access::Uniform)
                {
                    usage |= wgpu::BufferUsages::UNIFORM;
                }
                (0..b.count.max(1))
                    .map(|_| {
                        device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some(b.name),
                            size: b.bytes.max(16).next_multiple_of(4),
                            usage,
                            mapped_at_creation: false,
                        })
                    })
                    .collect()
            })
            .collect();
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("program parameters"),
            size: COMMANDS_MAX * PARAMS_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = |filter, mipmap_filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("program sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter,
                ..Default::default()
            })
        };
        let samplers = [
            sampler(wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Nearest),
            sampler(wgpu::FilterMode::Nearest, wgpu::MipmapFilterMode::Nearest),
            sampler(wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Linear),
        ];
        let params_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("program parameters"),
            layout: &pipelines.params,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &params,
                    offset: 0,
                    size: wgpu::BufferSize::new(64),
                }),
            }],
        });
        let mut runtime = ProgramRuntime {
            source: program,
            shading,
            images,
            views,
            samplers,
            bound: None,
            buffers,
            params,
            params_group,
            groups: Vec::new(),
            scene_group: None,
            targets: HashMap::new(),
            state: (program.init)(),
            commands: Vec::new(),
            uploads: None,
            tlas: (traces(program) && crate::gpu::ray_tracing())
                .then(|| crate::ray_tracing::tlas(device)),
        };
        // A program of its own resources only is bound now; the others when the frame's textures exist.
        if !needs_bind(shading, program) {
            runtime.make_groups(device, pipelines, &|_| None);
        }
        runtime
    }

    /// Makes the groups again for a view of `viewport` pixels and the frame's
    /// textures (`external` gives each by name; `key` stands for them): the
    /// images the size of the view are made again, at zero, when it changes.
    /// Nothing happens when neither changed, or when the program needs neither.
    /// Returns whether its images were made again.
    pub fn bind(
        &mut self,
        device: &wgpu::Device,
        pipelines: &ProgramPipelines,
        viewport: [u32; 2],
        key: usize,
        external: &dyn Fn(&str) -> Option<wgpu::TextureView>,
    ) -> bool {
        if !needs_bind(self.shading, self.source) || self.bound == Some((viewport, key)) {
            return false;
        }
        let remade = self.bound.is_none_or(|(v, _)| v != viewport);
        if remade {
            for (k, i) in self
                .source
                .images
                .iter()
                .enumerate()
                .filter(|(_, i)| i.viewport > 0)
            {
                (self.images[k], self.views[k]) = make_image(device, self.source, i, viewport);
            }
        }
        self.make_groups(device, pipelines, external);
        self.bound = Some((viewport, key));
        remade
    }

    fn make_groups(
        &mut self,
        device: &wgpu::Device,
        pipelines: &ProgramPipelines,
        external: &dyn Fn(&str) -> Option<wgpu::TextureView>,
    ) {
        let program = self.source;
        let (views, buffers, samplers) = (&self.views, &self.buffers, &self.samplers);
        let tlas = self.tlas.as_ref();
        let group = |label: &str,
                     layout: &wgpu::BindGroupLayout,
                     uses: &[ProgramUse],
                     instance: u32|
         -> wgpu::BindGroup {
            let element = |which: Which| match which {
                Which::First | Which::All | Which::Mip(_) => 0,
                Which::Instance => instance as usize,
                Which::Fixed(k) => k as usize,
                Which::Pick(table) => table.get(instance as usize).copied().unwrap_or(0) as usize,
            };
            let refs: Vec<Vec<&wgpu::TextureView>> =
                views.iter().map(|v| v.0.iter().collect()).collect();
            let frame: Vec<(u32, wgpu::TextureView)> = uses
                .iter()
                .filter_map(|u| external(u.resource).map(|v| (u.binding, v)))
                .collect();
            let mut entries = Vec::new();
            for u in uses {
                let resource = if u.access == Access::Acceleration {
                    // The scene's TLAS: a program that traces the scene runs only on a device that traces rays.
                    tlas.expect("a program that traces the scene, on a device without ray tracing")
                        .as_binding()
                } else if let Some((_, v)) = frame.iter().find(|(b, _)| *b == u.binding) {
                    wgpu::BindingResource::TextureView(v)
                } else if let Some(k) = program.images.iter().position(|i| i.name == u.resource) {
                    // An image binds all its textures as an array, one mip offset by the instance, or one element.
                    match u.which {
                        Which::All => wgpu::BindingResource::TextureViewArray(&refs[k]),
                        Which::Mip(offset) if !views[k].1.is_empty() => {
                            wgpu::BindingResource::TextureView(
                                &views[k].1[(instance as i64 + offset as i64)
                                    .clamp(0, views[k].1.len() as i64 - 1)
                                    as usize],
                            )
                        }
                        w => wgpu::BindingResource::TextureView(
                            &views[k].0[element(w).min(views[k].0.len() - 1)],
                        ),
                    }
                } else if let Some(k) = program.buffers.iter().position(|b| b.name == u.resource) {
                    buffers[k][element(u.which).min(buffers[k].len() - 1)].as_entire_binding()
                } else if u.resource == "nearestSampler" {
                    wgpu::BindingResource::Sampler(&samplers[1])
                } else if u.resource == "trilinearSampler" {
                    wgpu::BindingResource::Sampler(&samplers[2])
                } else {
                    wgpu::BindingResource::Sampler(&samplers[0])
                };
                entries.push(wgpu::BindGroupEntry {
                    binding: u.binding,
                    resource,
                });
            }
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &entries,
            })
        };
        self.groups = program
            .passes
            .iter()
            .zip(&pipelines.passes)
            .map(|(p, (_, layout))| {
                (0..p.instances.max(1))
                    .map(|i| group(p.name, layout, p.uses, i))
                    .collect()
            })
            .collect();
        self.scene_group = pipelines
            .scene
            .as_ref()
            .map(|layout| group("program (scene)", layout, program.scene_uses, 0));
    }

    /// Runs the plan for this frame: its commands, their parameters, and their uploads, ready to record.
    pub fn plan(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &ProgramFrame) {
        use wgpu::util::DeviceExt;
        let commands = (self.source.plan)(&mut *self.state, frame);
        let mut bytes = Vec::new();
        let mut n = 0u64;
        let mut upload: Vec<u32> = Vec::new();
        let mut offsets = Vec::new();
        for c in &commands {
            match c {
                ProgramCommand::Dispatch { params, .. }
                | ProgramCommand::DispatchIndirect { params, .. }
                | ProgramCommand::Draw { params, .. } => {
                    // Each dispatch or draw keeps its parameters in its own stride-sized slot of the params buffer.
                    assert!(
                        n < COMMANDS_MAX,
                        "a program's plan returned more than {COMMANDS_MAX} dispatches and draws"
                    );
                    bytes.resize((n * PARAMS_STRIDE) as usize, 0);
                    bytes.extend_from_slice(bytemuck::cast_slice(params));
                    n += 1;
                }
                ProgramCommand::Upload { words, .. } => {
                    offsets.push(upload.len() as u64 * 4);
                    upload.extend_from_slice(words);
                }
                _ => {}
            }
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.params, 0, &bytes);
        }
        self.uploads = (!upload.is_empty()).then(|| {
            (
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("program uploads"),
                    contents: bytemuck::cast_slice(&upload),
                    usage: wgpu::BufferUsages::COPY_SRC,
                }),
                offsets,
            )
        });
        self.commands = commands;
    }

    /// Whether the plan left commands not yet recorded.
    pub fn pending(&self) -> bool {
        !self.commands.is_empty()
    }

    fn image(&self, name: &str) -> Option<usize> {
        self.source.images.iter().position(|i| i.name == name)
    }

    fn buffer(&self, e: Element) -> &wgpu::Buffer {
        let k = self
            .source
            .buffers
            .iter()
            .position(|b| b.name == e.name)
            .unwrap_or_else(|| panic!("a program has no buffer `{}`", e.name));
        self.buffers[k]
            .get(e.index as usize)
            .unwrap_or_else(|| panic!("buffer `{}` has no element {}", e.name, e.index))
    }

    /// Every resource by name, for the inspector and the selftests' readbacks.
    pub fn handles(&self) -> ProgramHandles {
        let images = self.source.images.iter().zip(&self.images).map(|(i, t)| {
            (
                i.name,
                ProgramHandle::Image {
                    kind: i.kind,
                    textures: t.clone(),
                },
            )
        });
        let buffers = self
            .source
            .buffers
            .iter()
            .zip(&self.buffers)
            .map(|(b, x)| (b.name, ProgramHandle::Buffer(x.clone())));
        images.chain(buffers).collect()
    }

    /// The bytes of a buffer or an image, read back (a selftest): the texels
    /// of image `index` row by row, layer by layer.
    pub fn texture(&self, name: &str, index: u32) -> Option<&wgpu::Texture> {
        let k = self.image(name)?;
        self.images[k].get(index as usize)
    }

    /// Records the commands of a run (`ProgramRun`; each upload, clear, and
    /// copy in the run of the next pass command after it, those after the
    /// last in `BEFORE_SCENE`), calling `after` with each pass's name once its
    /// consecutive commands are recorded (the inspector).
    pub fn record(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        run: ProgramRun,
        bindings: &ProgramBindings,
        mut timing: Option<&mut crate::timing::Timing>,
        after: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) {
        let ProgramRun { runs, run } = run;
        if self.commands.is_empty() {
            return;
        }
        assert!(
            !self.groups.is_empty() || self.source.passes.is_empty(),
            "a program's groups are made when the frame's textures exist (ProgramRuntime::bind)"
        );
        let commands = std::mem::take(&mut self.commands);
        let s = Schedule::of(self.source, &commands, runs, run);
        let mut i = 0;
        let count = commands.len();
        while i < count {
            // Only this run's commands: runs of dispatches or draws of one pass go together, transfers one by one.
            if s.stages[i] != run {
                i += 1;
                continue;
            }
            match &commands[i] {
                ProgramCommand::Dispatch { pass, .. }
                | ProgramCommand::DispatchIndirect { pass, .. } => {
                    i = self.record_dispatches(
                        encoder,
                        (&s, i, *pass),
                        bindings,
                        timing.as_deref_mut(),
                        after,
                    );
                }
                ProgramCommand::Draw { pass, .. } => {
                    i = self.record_draws(
                        device,
                        encoder,
                        (&s, i, *pass),
                        bindings,
                        timing.as_deref_mut(),
                        after,
                    );
                }
                command => {
                    self.record_transfer(encoder, command, s.uploads[i]);
                    i += 1;
                }
            }
        }
        self.commands = commands;
    }

    /// An upload (from its staging slot `upload`), a clear, or a copy, recorded.
    fn record_transfer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        command: &ProgramCommand,
        upload: usize,
    ) {
        match command {
            ProgramCommand::Upload {
                buffer,
                offset,
                words,
            } => {
                let (staging, offsets) = self.uploads.as_ref().expect("the uploads");
                let to = self.buffer(*buffer);
                encoder.copy_buffer_to_buffer(
                    staging,
                    offsets[upload],
                    to,
                    *offset,
                    words.len() as u64 * 4,
                );
            }
            ProgramCommand::Clear(e) => {
                // A clear empties one element of a buffer or image, or every one (index MAX).
                let pick = |k: usize| e.index == u32::MAX || k == e.index as usize;
                if let Some(b) = self.source.buffers.iter().position(|b| b.name == e.name) {
                    for (_, x) in self.buffers[b].iter().enumerate().filter(|(k, _)| pick(*k)) {
                        encoder.clear_buffer(x, 0, None);
                    }
                } else {
                    let k = self
                        .image(e.name)
                        .unwrap_or_else(|| panic!("a program has no image or buffer `{}`", e.name));
                    for (_, t) in self.images[k].iter().enumerate().filter(|(k, _)| pick(*k)) {
                        encoder.clear_texture(t, &wgpu::ImageSubresourceRange::default());
                    }
                }
            }
            ProgramCommand::Copy { from, to, bytes } => {
                encoder.copy_buffer_to_buffer(self.buffer(*from), 0, self.buffer(*to), 0, *bytes);
            }
            _ => unreachable!("a transfer"),
        }
    }

    /// The consecutive dispatches of compute pass `pass` from command `i` of the schedule, in one compute pass, or
    /// one compute pass each where the pass reads one mip level of an image and writes another (`chains_mips`);
    /// `after` called once they are recorded. Where the commands after them start.
    fn record_dispatches(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        (s, i, pass): (&Schedule, usize, &'static str),
        bindings: &ProgramBindings,
        mut timing: Option<&mut crate::timing::Timing>,
        after: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) -> usize {
        let p = s.pass_index(pass);
        let PassPipeline::Compute(pipeline) = &bindings.pipelines.passes[p].0 else {
            panic!("`{pass}` is a raster pass: draw it")
        };
        let mut end = i;
        while end < s.commands.len()
            && s.stages[end] == s.stage
            && s.commands[end].pass() == Some(pass)
            && !matches!(s.commands[end], ProgramCommand::Draw { .. })
        {
            end += 1;
        }
        let span = timing.as_mut().and_then(|t| t.compute_writes(pass));
        // A pass that reads one mip level of an image and writes another gets a compute pass per dispatch; the
        // others record all their dispatches in one.
        let width = if chains_mips(&self.source.passes[p]) {
            1
        } else {
            (end - i).max(1)
        };
        for start in (i..end).step_by(width) {
            let run = start..(start + width).min(end);
            // The span's start goes in the first compute pass and its end in the last; a pass between has neither.
            let (first, last) = (run.start == i, run.end == end);
            let mut cp = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(pass),
                timestamp_writes: span
                    .as_ref()
                    .filter(|_| first || last)
                    .map(|t| t.compute_span(first, last)),
            });
            cp.set_pipeline(pipeline);
            cp.set_bind_group(0, bindings.frame, &[]);
            cp.set_bind_group(1, bindings.shading, &[]);
            for k in run {
                self.record_dispatch(&mut cp, s, k, p);
            }
        }
        after(encoder, pass);
        end
    }

    /// Command `k` of the schedule, a dispatch of compute pass `p`, into `cp`: its parameters, its instance's
    /// group, and its workgroups.
    fn record_dispatch(&self, cp: &mut wgpu::ComputePass<'_>, s: &Schedule, k: usize, p: usize) {
        match &s.commands[k] {
            ProgramCommand::Dispatch {
                groups, instance, ..
            } => {
                cp.set_bind_group(
                    2,
                    &self.params_group,
                    &[(s.slots[k] * PARAMS_STRIDE) as u32],
                );
                cp.set_bind_group(3, &self.groups[p][*instance as usize], &[]);
                if groups.iter().all(|g| *g > 0) {
                    cp.dispatch_workgroups(groups[0], groups[1], groups[2]);
                }
            }
            ProgramCommand::DispatchIndirect {
                buffer,
                offset,
                instance,
                ..
            } => {
                cp.set_bind_group(
                    2,
                    &self.params_group,
                    &[(s.slots[k] * PARAMS_STRIDE) as u32],
                );
                cp.set_bind_group(3, &self.groups[p][*instance as usize], &[]);
                cp.dispatch_workgroups_indirect(self.buffer(*buffer), *offset);
            }
            _ => unreachable!(),
        }
    }

    /// The consecutive draws of raster pass `pass` from command `i` of the schedule, each a render pass into its
    /// images over the draw's size (or into a target of that size it never writes, when it has none); `after`
    /// called once they are recorded. Where the commands after them start.
    fn record_draws(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        (s, i, pass): (&Schedule, usize, &'static str),
        bindings: &ProgramBindings,
        mut timing: Option<&mut crate::timing::Timing>,
        after: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) -> usize {
        let p = s.pass_index(pass);
        let PassPipeline::Raster(_) = &bindings.pipelines.passes[p].0 else {
            panic!("`{pass}` is a compute pass: dispatch it")
        };
        let mut end = i;
        while end < s.commands.len()
            && s.stages[end] == s.stage
            && s.commands[end].pass() == Some(pass)
            && matches!(s.commands[end], ProgramCommand::Draw { .. })
        {
            end += 1;
        }
        let span = timing.as_mut().and_then(|t| t.render_writes(pass));
        let PassKind::Raster { targets, depth, .. } = self.source.passes[p].kind else {
            unreachable!()
        };
        for k in i..end {
            let ProgramCommand::Draw { size, instance, .. } = &s.commands[k] else {
                unreachable!()
            };
            let size = [size[0].max(1), size[1].max(1)];
            let writes = span
                .as_ref()
                .filter(|_| k == i || k + 1 == end)
                .map(|t| t.span(k == i, k + 1 == end));
            if !targets.is_empty() {
                // A pass with images of its own draws into them, cleared, over the draw's corner of them.
                let mut rp = self.begin_drawn(encoder, (pass, targets, depth), writes);
                rp.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
                rp.set_scissor_rect(0, 0, size[0], size[1]);
                self.draw_meshes(&mut rp, (s, k, p, *instance), bindings);
                continue;
            }
            self.targets.entry(size).or_insert_with(|| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("program raster target"),
                        size: wgpu::Extent3d {
                            width: size[0],
                            height: size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: TARGET_FORMAT,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            });
            let target = &self.targets[&size];
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(pass),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.draw_meshes(&mut rp, (s, k, p, *instance), bindings);
        }
        after(encoder, pass);
        end
    }

    /// A render pass into raster pass `pass`'s own images (their first mip): its colour images and its depth
    /// image, each cleared to zero and kept.
    fn begin_drawn<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        (pass, targets, depth): (&'static str, &[&'static str], Option<&'static str>),
        writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> wgpu::RenderPass<'e> {
        let view = |name: &str| {
            let (whole, levels) = &self.views[self.image(name).expect("a program image")];
            levels.first().unwrap_or(&whole[0])
        };
        let colour: Vec<Option<wgpu::RenderPassColorAttachment>> = targets
            .iter()
            .map(|t| {
                Some(wgpu::RenderPassColorAttachment {
                    view: view(t),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect();
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(pass),
            color_attachments: &colour,
            depth_stencil_attachment: depth.map(|d| wgpu::RenderPassDepthStencilAttachment {
                view: view(d),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: writes,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// Command `k`'s draw of every mesh with pass `p`'s pipeline and its bind groups (instance = object index).
    fn draw_meshes(
        &self,
        rp: &mut wgpu::RenderPass<'_>,
        (s, k, p, instance): (&Schedule, usize, usize, u32),
        bindings: &ProgramBindings,
    ) {
        let PassPipeline::Raster(pipeline) = &bindings.pipelines.passes[p].0 else {
            unreachable!()
        };
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, bindings.frame, &[]);
        rp.set_bind_group(1, bindings.shading, &[]);
        rp.set_bind_group(
            2,
            &self.params_group,
            &[(s.slots[k] * PARAMS_STRIDE) as u32],
        );
        rp.set_bind_group(3, &self.groups[p][instance as usize], &[]);
        rp.set_vertex_buffer(0, bindings.meshes.vertices.slice(..));
        rp.set_vertex_buffer(1, bindings.meshes.objects.slice(..));
        rp.set_index_buffer(bindings.meshes.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (o, range) in bindings.meshes.ranges.iter().enumerate() {
            rp.draw_indexed(range.clone(), 0, o as u32..o as u32 + 1);
        }
    }

    /// Ends the frame's recording: its commands and uploads are spent.
    pub fn finish(&mut self) {
        self.commands.clear();
        self.uploads = None;
    }
}

/// When a program's commands record: each command's run (the run of the next pass command after it; those after
/// the last, `BEFORE_SCENE`), its parameters' slot, and its upload's; and the run being recorded.
struct Schedule<'a> {
    source: &'static crate::investigation::ShadingProgram,
    commands: &'a [ProgramCommand],
    stages: Vec<u32>,
    slots: Vec<u64>,
    uploads: Vec<usize>,
    stage: u32,
}

impl<'a> Schedule<'a> {
    fn of(
        source: &'static crate::investigation::ShadingProgram,
        commands: &'a [ProgramCommand],
        runs: &[u32],
        stage: u32,
    ) -> Schedule<'a> {
        let mut s = Schedule {
            source,
            commands,
            stages: vec![BEFORE_SCENE; commands.len()],
            slots: vec![0u64; commands.len()],
            uploads: vec![0usize; commands.len()],
            stage,
        };
        let mut next = None;
        for (i, c) in commands.iter().enumerate().rev() {
            if let Some(p) = c.pass() {
                next = Some(runs[s.pass_index(p)]);
            }
            s.stages[i] = next.unwrap_or(BEFORE_SCENE);
        }
        let (mut slot, mut upload) = (0u64, 0usize);
        for (i, c) in commands.iter().enumerate() {
            s.slots[i] = slot;
            s.uploads[i] = upload;
            if c.pass().is_some() {
                slot += 1;
            }
            if matches!(c, ProgramCommand::Upload { .. }) {
                upload += 1;
            }
        }
        s
    }

    /// The index of the program's pass `name`.
    fn pass_index(&self, name: &str) -> usize {
        self.source
            .passes
            .iter()
            .position(|p| p.name == name)
            .unwrap_or_else(|| panic!("a program has no pass `{name}`"))
    }
}

/// Whether `pass` reads one mip level of an image and writes another (`Which::Mip` uses of one image at two
/// offsets). Within one compute pass, wgpu 30 binds the level a dispatch writes while it is still in the layout a
/// read left it in (the Vulkan validation layer's VUID-vkCmdDraw-None-09600); with a compute pass per dispatch, it
/// does not.
fn chains_mips(pass: &ProgramPass) -> bool {
    pass.uses.iter().any(|a| {
        pass.uses.iter().any(|b| {
            a.resource == b.resource
                && matches!((a.which, b.which), (Which::Mip(x), Which::Mip(y)) if x != y)
        })
    })
}
