//! The frame as a render graph: nodes (passes) that read and write named
//! resources, built from an investigation's `SceneShading` and the lab's own
//! passes (the scene pass, the overlay, the composite). The renderer runs a
//! frame in the graph's order (src/renderer/), the viewer draws it with
//! each node's GPU time (the graph panel), and any resource can be shown as
//! it stood right after any node (the inspector, `<node>.<resource>`).
//!
//! The order comes from the declarations: for each resource, its accesses
//! keep their declared order (a writer before the readers after it, those
//! readers before the next writer), and nodes with no path between them keep
//! the order they are declared in. A node whose writes nothing live reads is
//! culled. `lint` checks the declarations against the WGSL: what each entry
//! point reads and writes, from naga's validator, must be what its pass
//! lists, so the graph's edges are the shaders' real data flow.

use crate::investigation::SceneShading;
use crate::pipelines::chain_binding;
use anyhow::Result;
use naga::valid::GlobalUse;
use std::collections::BTreeSet;
use std::fmt::Write as _;

mod lint;
mod report;
mod scene;
mod show;
pub use lint::*;
pub use report::Report as GraphReport;
pub use scene::*;
pub use show::*;

/// The names of the lab's own nodes (the depth views' raster pass, `Overlay`,
/// `Composite`, and the scene pass of a frame without a shading).
pub const LAB_NODES: [&str; 4] = ["depthViews", "overlay", "composite", "scene"];

/// The lower-case prefix every camel-case name with one shares (`o3de` of
/// `o3deMergeCS`, `o3dePrepassFS`); the lab's own names (`overlay`) have none.
pub(crate) fn graph_prefix<'a>(names: impl Iterator<Item = &'a str>) -> &'a str {
    let mut prefix: Option<&str> = None;
    for name in names.filter(|n| !LAB_NODES.contains(n)) {
        let head = name
            .find(|c: char| c.is_ascii_uppercase())
            .map_or(name, |i| &name[..i]);
        if head == name {
            continue;
        }
        match prefix {
            None => prefix = Some(head),
            Some(p) if p != head => return "",
            _ => {}
        }
    }
    prefix.unwrap_or("")
}

/// How long a resource lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifetime {
    /// Provided by the lab: `hdr` (what the frame shows), `depth` (the
    /// scene pass's), `overlay`, and `frame`.
    Imported,
    /// Made by its first writer this frame, read until its last reader.
    Transient,
    /// Kept across frames, rewritten only when what it is computed from
    /// changes (the update passes' volumes and buffers, the depth views).
    Persistent,
    /// A chain target or buffer the frame reads from the frames before it
    /// (`SceneShading::history`): kept from frame to frame, made again (zero)
    /// when the viewport's size changes.
    History,
}

impl Lifetime {
    pub fn name(self) -> &'static str {
        match self {
            Lifetime::Imported => "imported",
            Lifetime::Transient => "transient",
            Lifetime::Persistent => "persistent",
            Lifetime::History => "history",
        }
    }
}

/// What a resource is.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A 2D texture: the viewport's size divided by `divisor` (0: chosen by
    /// the state, `SceneShading::resolution`), with `samples` samples.
    Texture {
        format: wgpu::TextureFormat,
        divisor: u32,
        samples: u32,
    },
    /// A storage buffer of `words_per_tile` u32 per `tile` x `tile` pixels.
    Buffer { words_per_tile: u32, tile: u32 },
    /// An update pass's storage buffer (`UpdateBuffer`).
    UpdateBuffer,
    /// A square depth texture array (`DepthViews`).
    DepthArray { size: u32, layers: u32 },
    /// A 3D texture with mips (`ShadingVolume`).
    Volume {
        format: wgpu::TextureFormat,
        size: [u32; 3],
        mips: u32,
    },
    /// A program's image (`ProgramImage`): `count` textures of its kind and size.
    /// `viewport`: 0, `size`; otherwise the view's size divided by it. `mips`: its levels at most.
    Image {
        kind: crate::investigation::ImageKind,
        format: wgpu::TextureFormat,
        size: [u32; 3],
        count: u32,
        mips: u32,
        viewport: u32,
    },
    /// A program's buffer (`ProgramBuffer`), `bytes` long.
    Bytes { bytes: u64 },
}

impl Shape {
    /// A short description: format and size.
    pub fn describe(&self) -> String {
        match self {
            Shape::Texture {
                format,
                divisor,
                samples,
            } => {
                let size = match divisor {
                    0 => "viewport / state".to_string(),
                    1 => "viewport".to_string(),
                    d => format!("viewport / {d}"),
                };
                let samples = if *samples > 1 {
                    format!(", {samples}x MSAA")
                } else {
                    String::new()
                };
                format!("{format:?}, {size}{samples}")
            }
            Shape::Buffer {
                words_per_tile,
                tile,
            } => format!("{words_per_tile} u32 per {tile}x{tile} pixels"),
            Shape::UpdateBuffer => "u32 buffer".to_string(),
            Shape::DepthArray { size, layers } => {
                format!("Depth32Float, {size}x{size}, {layers} layers")
            }
            Shape::Volume { format, size, mips } => format!(
                "{format:?}, {}x{}x{}, {mips} mips",
                size[0], size[1], size[2]
            ),
            Shape::Image {
                kind,
                format,
                size,
                count,
                mips,
                viewport,
            } => {
                let extent = match kind {
                    crate::investigation::ImageKind::D2 if *viewport > 0 => {
                        if *viewport == 1 {
                            "viewport".to_string()
                        } else {
                            format!("viewport / {viewport}")
                        }
                    }
                    crate::investigation::ImageKind::D2 => format!("{}x{}", size[0], size[1]),
                    crate::investigation::ImageKind::D2Array => {
                        format!("{}x{}, {} layers", size[0], size[1], size[2])
                    }
                    crate::investigation::ImageKind::D3 => {
                        format!("{}x{}x{}", size[0], size[1], size[2])
                    }
                };
                let count = if *count > 1 {
                    format!(", {count} of them")
                } else {
                    String::new()
                };
                let mips = if *mips > 1 {
                    ", mips".to_string()
                } else {
                    String::new()
                };
                format!("{format:?}, {extent}{mips}{count}")
            }
            Shape::Bytes { bytes } => format!("{bytes} bytes"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Resource {
    pub name: &'static str,
    pub lifetime: Lifetime,
    pub shape: Shape,
}

/// What the renderer runs for a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Update pass `i` of `SceneShading::update` (run when its plan's key changes).
    Update(usize),
    /// Raster pass `i` of `SceneShading::rasters`: the scene's meshes (the depth views one render pass per layer,
    /// drawn when what they see changes).
    Raster(usize),
    /// The scene pass of a frame without a shading: the scene's meshes, MSAA, into `hdr`.
    Scene,
    /// Compute pass `i` of `SceneShading::passes`.
    Compute(usize),
    /// Pass `i` of the program (`ShadingProgram::passes`): its commands this frame.
    Program(usize),
    /// The lab's overlay (lines, boxes, points), depth-tested against the scene.
    Overlay,
    /// The lab's composite: `hdr` tone-mapped, under the overlay, into the frame.
    Composite,
}

#[derive(Clone, Debug)]
pub struct Node {
    /// Its name in the inspector (`<node>.<resource>`): its entry point, or
    /// the lab's name for its own passes.
    pub name: &'static str,
    pub step: Step,
    pub reads: Vec<&'static str>,
    pub writes: Vec<&'static str>,
    /// Its row in the GPU timing (src/timing.rs).
    pub timing: &'static str,
    /// It runs only when what it computes from changes.
    pub cached: bool,
}

/// A frame's graph: its nodes in declaration order and its resources, with
/// the order, the culled nodes, and each resource's lifetime once compiled.
#[derive(Clone, Debug)]
pub struct FrameGraph {
    pub nodes: Vec<Node>,
    pub resources: Vec<Resource>,
    /// Edges between nodes (from, to), by index into `nodes`: data (a writer
    /// to a reader of what it wrote) and order (a reader to the next writer,
    /// a writer to the next writer).
    pub edges: Vec<(usize, usize, Edge)>,
    /// The nodes in execution order.
    pub order: Vec<usize>,
    /// Whether each node runs (indexed as `nodes`): false when nothing live
    /// reads what it writes (a node that writes a history resource, or one
    /// that is cached, always runs).
    pub live: Vec<bool>,
    /// What is wrong with the declarations.
    pub errors: Vec<String>,
    /// How the investigation shows its resources (`SceneShading::shows`).
    pub shows: Vec<(&'static str, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// What the first node writes, the second reads: the resource by index.
    Data(usize),
    /// The second overwrites what the first read or wrote.
    Order(usize),
}

impl FrameGraph {
    /// The graph of a frame drawn with `shading` (none: the lab's own scene
    /// pass), keeping alive the nodes that write `sinks` (an image kind's
    /// chain reads; the inspected resource) besides what the frame shows.
    pub fn new(shading: Option<&'static SceneShading>, sinks: &[&str]) -> FrameGraph {
        let mut nodes = Vec::new();
        let mut resources: Vec<Resource> = vec![
            Resource {
                name: "hdr",
                lifetime: Lifetime::Imported,
                shape: Shape::Texture {
                    format: crate::gpu::HDR_FORMAT,
                    divisor: 1,
                    samples: 1,
                },
            },
            Resource {
                name: "depth",
                lifetime: Lifetime::Imported,
                shape: Shape::Texture {
                    format: crate::gpu::DEPTH_FORMAT,
                    divisor: 1,
                    samples: crate::gpu::MSAA,
                },
            },
        ];
        if let Some(s) = shading {
            Self::shading_resources(s, &mut resources);
        }
        // The program's scene group: what the scene pass reads of it, but what the chain's passes declare they read.
        let chain_reads: Vec<&str> = shading.map_or(Vec::new(), |s| {
            s.passes
                .iter()
                .flat_map(|p| p.reads.iter().copied())
                .collect()
        });
        let scene_uses: Vec<&'static str> = shading
            .and_then(|s| s.program)
            .map_or(Vec::new(), |p| program_reads(p.scene_uses))
            .into_iter()
            .filter(|r| !chain_reads.contains(r))
            .collect();
        resources.push(Resource {
            name: "overlay",
            lifetime: Lifetime::Imported,
            shape: Shape::Texture {
                format: crate::gpu::OVERLAY_FORMAT,
                divisor: 1,
                samples: 1,
            },
        });
        resources.push(Resource {
            name: "frame",
            lifetime: Lifetime::Imported,
            shape: Shape::Texture {
                format: crate::gpu::FRAME_FORMAT,
                divisor: 1,
                samples: 1,
            },
        });
        let mut errors = Vec::new();
        match shading {
            Some(s) => Self::shading_nodes(s, &scene_uses, &mut nodes, &mut errors),
            None => nodes.push(Node {
                name: "scene",
                step: Step::Scene,
                reads: Vec::new(),
                writes: vec!["hdr", "depth"],
                timing: "scene pass",
                cached: false,
            }),
        }
        nodes.push(Node {
            name: "overlay",
            step: Step::Overlay,
            reads: vec!["depth"],
            writes: vec!["overlay"],
            timing: "overlay",
            cached: false,
        });
        nodes.push(Node {
            name: "composite",
            step: Step::Composite,
            reads: vec!["hdr", "overlay"],
            writes: vec!["frame"],
            timing: "composite",
            cached: false,
        });
        let shows = shading.map_or(Vec::new(), |s| s.shows.to_vec());
        let mut graph = FrameGraph {
            nodes,
            resources,
            edges: Vec::new(),
            order: Vec::new(),
            live: Vec::new(),
            errors,
            shows,
        };
        graph.check_declarations(shading);
        graph.compile(sinks);
        graph
    }

    /// The shading's own resources: its targets, buffers, depth views, volumes, update buffers, and program images
    /// and buffers.
    fn shading_resources(s: &'static SceneShading, resources: &mut Vec<Resource>) {
        for t in s.targets {
            // A target the state sizes takes divisor 0; one the scene pass or pre-pass draws into is multisampled.
            let divisor = if s.resolution.is_some_and(|r| r.targets.contains(&t.name)) {
                0
            } else {
                t.divisor
            };
            let samples = if s.attachment(t.name) {
                crate::gpu::MSAA
            } else {
                1
            };
            resources.push(Resource {
                name: t.name,
                lifetime: if s.history.contains(&t.name) {
                    Lifetime::History
                } else {
                    Lifetime::Transient
                },
                shape: Shape::Texture {
                    format: t.format,
                    divisor,
                    samples,
                },
            });
        }
        let life = |name: &str| {
            if s.history.contains(&name) {
                Lifetime::History
            } else {
                Lifetime::Transient
            }
        };
        for b in s.buffers {
            resources.push(Resource {
                name: b.name,
                lifetime: life(b.name),
                shape: Shape::Buffer {
                    words_per_tile: b.words_per_tile,
                    tile: b.tile,
                },
            });
        }
        if let Some(d) = s.depth_views {
            resources.push(Resource {
                name: d.name,
                lifetime: Lifetime::Persistent,
                shape: Shape::DepthArray {
                    size: d.size,
                    layers: d.vertices.len() as u32,
                },
            });
        }
        for v in s.volumes {
            resources.push(Resource {
                name: v.name,
                lifetime: Lifetime::Persistent,
                shape: Shape::Volume {
                    format: v.format,
                    size: v.size,
                    mips: v.mips,
                },
            });
        }
        if let Some(u) = s.update {
            for b in u.buffers {
                resources.push(Resource {
                    name: b.name,
                    lifetime: Lifetime::Persistent,
                    shape: Shape::UpdateBuffer,
                });
            }
        }
        if let Some(program) = s.program {
            for i in program.images {
                resources.push(Resource {
                    name: i.name,
                    lifetime: Lifetime::Persistent,
                    shape: Shape::Image {
                        kind: i.kind,
                        format: i.format,
                        size: i.size,
                        count: i.count,
                        mips: i.mips,
                        viewport: i.viewport,
                    },
                });
            }
            for b in program.buffers {
                resources.push(Resource {
                    name: b.name,
                    lifetime: Lifetime::Persistent,
                    shape: Shape::Bytes { bytes: b.bytes },
                });
            }
        }
    }

    /// The shading's declarations that cannot hold, as errors: compute passes that never run, passes after a scene
    /// pass that writes the frame, a history of no target, a view of no resource or that does not parse.
    fn check_declarations(&mut self, shading: Option<&'static SceneShading>) {
        if let Some(s) = shading.filter(|s| !s.chained() && !s.passes.is_empty()) {
            self.errors.push(format!(
                "{}: compute passes without a raster pass that writes targets never run",
                s.name()
            ));
        }
        let after_scene = |s: &SceneShading| {
            s.nodes
                .iter()
                .skip_while(|n| **n != crate::investigation::FrameNode::Raster(s.scene))
                .any(|n| matches!(n, crate::investigation::FrameNode::Compute(_)))
        };
        if let Some(s) = shading.filter(|s| s.scene_pass().targets().is_empty() && after_scene(s)) {
            self.errors.push(format!("{}: passes after a scene pass that writes the frame (no outputs) have nothing to read", s.name()));
        }
        if let Some(s) = shading {
            for h in s.history {
                // A history keeps a target or a buffer from one frame to the next, so it must name one.
                if !s.targets.iter().any(|t| t.name == *h)
                    && !s.buffers.iter().any(|b| b.name == *h)
                {
                    self.errors.push(format!(
                        "{}: history `{h}` is none of its targets or buffers",
                        s.name()
                    ));
                }
            }
            for (name, spec) in s.shows {
                if self.resource(name).is_none() {
                    self.errors.push(format!(
                        "{}: shows `{name}`, which is no resource",
                        s.name()
                    ));
                }
                if let Err(e) = parse_view(spec) {
                    self.errors
                        .push(format!("{}: shows `{name}` as `{spec}`: {e}", s.name()));
                }
            }
        }
    }

    /// The graph of the current investigation's frame.
    pub fn current(sinks: &[&str]) -> FrameGraph {
        FrameGraph::new(crate::investigation::current().scene_shading(), sinks)
    }

    /// The nodes of a shading's frame, in its order (`SceneShading::nodes`),
    /// and what is wrong with that order.
    fn shading_nodes(
        s: &'static SceneShading,
        scene_uses: &[&'static str],
        nodes: &mut Vec<Node>,
        errors: &mut Vec<String>,
    ) {
        use crate::investigation::FrameNode;
        let chained = s.chained();
        let frame = s.nodes;
        let mut named: Vec<&'static str> = Vec::new();
        let mut unique = |entry: &'static str| -> &'static str {
            // A pass placed again is named `<entry>#2`, `#3`, and so on, so every node's name is its own.
            let k = named.iter().filter(|n| **n == entry).count();
            named.push(entry);
            if k == 0 {
                entry
            } else {
                Box::leak(format!("{entry}#{}", k + 1).into_boxed_str())
            }
        };
        let computes = s.passes;
        let updates = s.update.map_or(&[][..], |u| u.passes);
        let programs = s.program.map_or(&[][..], |p| p.passes);
        // How many times each declared node is placed.
        let mut placed = std::collections::BTreeMap::<FrameNode, usize>::new();
        let mut leading = true;
        for node in frame.iter() {
            // Each placed node is counted, and the update passes must all come first.
            *placed.entry(*node).or_default() += 1;
            let update = matches!(node, FrameNode::Update(_));
            if update && !leading {
                errors.push(format!(
                    "{}: update passes run before the frame; list them first",
                    s.name()
                ));
            }
            leading &= update;
            match *node {
                FrameNode::Update(i) => match updates.get(i) {
                    Some(p) => nodes.push(Node {
                        name: p.entry,
                        step: Step::Update(i),
                        reads: p.reads.to_vec(),
                        writes: p.writes.to_vec(),
                        timing: p.entry,
                        cached: true,
                    }),
                    None => errors.push(format!("{}: no update pass {i}", s.name())),
                },
                FrameNode::Raster(i) => match s.rasters.get(i) {
                    Some(r) => nodes.extend(Self::raster_node(s, i, r, scene_uses, errors)),
                    None => errors.push(format!("{}: no raster pass {i}", s.name())),
                },
                FrameNode::Compute(i) => match computes.get(i) {
                    // Without a chain they never run (an error below).
                    Some(p) if chained => nodes.push(Node {
                        name: unique(p.entry),
                        step: Step::Compute(i),
                        reads: p.reads.to_vec(),
                        writes: p.writes.to_vec(),
                        timing: p.entry,
                        cached: false,
                    }),
                    Some(_) => {}
                    None => errors.push(format!("{}: no compute pass {i}", s.name())),
                },
                FrameNode::Program(i) => match programs.get(i) {
                    Some(p) => nodes.push(Node {
                        name: p.name,
                        step: Step::Program(i),
                        reads: program_reads(p.uses),
                        writes: program_pass_writes(p),
                        timing: p.name,
                        cached: false,
                    }),
                    None => errors.push(format!("{}: no program pass {i}", s.name())),
                },
            }
        }
        Self::check_placed(s, &placed, errors);
    }

    /// A raster pass's node. Besides the scene pass, it runs only in a chain (no node without one). With a chain it
    /// reads its declared reads (and, unless it uses only some of what it binds, the program's scene uses) and the
    /// depth it tests against; it writes its targets (or the HDR target), and the depth it writes or the depth
    /// views' layers. Without one, the scene pass writes the HDR target and the depth, reading the program's scene
    /// uses alone.
    fn raster_node(
        s: &'static SceneShading,
        i: usize,
        r: &'static crate::investigation::RasterPass,
        scene_uses: &[&'static str],
        errors: &mut Vec<String>,
    ) -> Option<Node> {
        use crate::investigation::{RasterColor, RasterDepth};
        let chained = s.chained();
        if !chained && i != s.scene {
            return None;
        }
        let (reads, writes) = if chained {
            let mut reads = r.reads.to_vec();
            if !r.some_reads {
                reads.extend(scene_uses.iter().copied().filter(|u| !r.reads.contains(u)));
            }
            let mut writes = match r.color {
                RasterColor::Hdr => vec!["hdr"],
                RasterColor::Targets(t) => t.to_vec(),
            };
            match (r.depth, s.depth_views) {
                (RasterDepth::Write, _) if r.depth_first => writes.insert(0, "depth"),
                (RasterDepth::Write, _) => writes.push("depth"),
                (RasterDepth::Test, _) => reads.push("depth"),
                (RasterDepth::Layers, Some(d)) => writes.push(d.name),
                (RasterDepth::Layers, None) => {
                    errors.push(format!(
                        "{}: `{}` draws depth views it has none of",
                        s.name(),
                        r.name
                    ));
                }
            }
            (reads, writes)
        } else {
            (scene_uses.to_vec(), vec!["hdr", "depth"])
        };
        Some(Node {
            name: r.name,
            step: Step::Raster(i),
            reads,
            writes,
            timing: r.timing,
            cached: r.depth == RasterDepth::Layers,
        })
    }

    /// Each declared node once in the frame, and a raster pass that tests against the depth after one that writes
    /// it: what is not, as errors.
    fn check_placed(
        s: &'static SceneShading,
        placed: &std::collections::BTreeMap<crate::investigation::FrameNode, usize>,
        errors: &mut Vec<String>,
    ) {
        use crate::investigation::FrameNode;
        let updates = s.update.map_or(&[][..], |u| u.passes);
        let programs = s.program.map_or(&[][..], |p| p.passes);
        let computes = s.passes;
        // Each declared node once, and a pass that tests against the depth after one that writes it.
        let count = |n: FrameNode| placed.get(&n).copied().unwrap_or(0);
        let mut wanted: Vec<(FrameNode, String)> = s
            .rasters
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    FrameNode::Raster(i),
                    format!("the {} `{}`", r.timing, r.name),
                )
            })
            .collect();
        wanted.extend(
            updates
                .iter()
                .enumerate()
                .map(|(i, p)| (FrameNode::Update(i), format!("update pass `{}`", p.entry))),
        );
        wanted.extend(computes.iter().enumerate().map(|(i, p)| {
            (
                FrameNode::Compute(i),
                format!("compute pass {i} `{}`", p.entry),
            )
        }));
        wanted.extend(
            programs
                .iter()
                .enumerate()
                .map(|(i, p)| (FrameNode::Program(i), format!("program pass `{}`", p.name))),
        );
        for (node, what) in wanted {
            match count(node) {
                1 => {}
                0 => errors.push(format!("{}: {what} is in no node of the frame", s.name())),
                n => errors.push(format!("{}: {what} is in {n} nodes of the frame", s.name())),
            }
        }
        Self::check_depth_order(s, errors);
    }

    /// Every raster pass that tests against the depth after one that writes it: an error for each that comes
    /// first (the pre-pass after the scene pass), or that no raster pass writes for.
    fn check_depth_order(s: &'static SceneShading, errors: &mut Vec<String>) {
        use crate::investigation::{FrameNode, RasterDepth};
        let mut written = false;
        for node in s.nodes {
            // In order: a pass that writes the depth makes the passes after it able to test against it.
            let FrameNode::Raster(i) = *node else {
                continue;
            };
            let Some(r) = s.rasters.get(i) else { continue };
            match r.depth {
                RasterDepth::Write => written = true,
                RasterDepth::Test if !written => {
                    let writer = s.rasters.iter().find(|w| w.depth == RasterDepth::Write);
                    errors.push(match writer {
                        Some(w) => format!(
                            "{}: the {} comes after the {}, which tests against its depth",
                            s.name(),
                            w.timing,
                            r.timing
                        ),
                        None => format!(
                            "{}: the {} `{}` tests against a depth no raster pass writes",
                            s.name(),
                            r.timing,
                            r.name
                        ),
                    });
                }
                RasterDepth::Test | RasterDepth::Layers => {}
            }
        }
    }

    pub fn resource(&self, name: &str) -> Option<usize> {
        self.resources.iter().position(|r| r.name == name)
    }

    pub fn node(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    fn compile(&mut self, sinks: &[&str]) {
        self.check_names();
        // Edges, per resource, in declaration order.
        let mut edges = Vec::new();
        for (r, resource) in self.resources.iter().enumerate() {
            // Walking the nodes in order, each resource keeps its last writer and the readers since.
            let mut writer: Option<usize> = None;
            let mut readers: Vec<usize> = Vec::new();
            for (i, n) in self.nodes.iter().enumerate() {
                let reads = n.reads.contains(&resource.name);
                let writes = n.writes.contains(&resource.name);
                if reads {
                    // A read follows the last writer; with none, the resource outlives frames, or the node writes it.
                    match writer {
                        Some(w) if w != i => edges.push((w, i, Edge::Data(r))),
                        Some(_) => {}
                        None if matches!(
                            resource.lifetime,
                            Lifetime::Persistent | Lifetime::History
                        ) => {}
                        // A node that reads and writes it first reads what it writes itself.
                        None if writes => {}
                        None => self.errors.push(format!(
                            "{} reads `{}` before any node writes it",
                            n.name, resource.name
                        )),
                    }
                    readers.push(i);
                }
                if writes {
                    // A write waits for the reads of the last value, and for its writer.
                    for &reader in readers.iter().filter(|&&x| x != i) {
                        edges.push((reader, i, Edge::Order(r)));
                    }
                    if let Some(w) = writer.filter(|&w| w != i && !readers.contains(&w)) {
                        edges.push((w, i, Edge::Order(r)));
                    }
                    writer = Some(i);
                    readers.clear();
                }
            }
        }
        edges.sort_by_key(|e| (e.0, e.1));
        edges.dedup_by_key(|e| (e.0, e.1, e.2));
        self.edges = edges;
        // The order: ready nodes, the first declared first.
        let count = self.nodes.len();
        let mut incoming = vec![0usize; count];
        for e in &self.edges {
            incoming[e.1] += 1;
        }
        let mut done = vec![false; count];
        while self.order.len() < count {
            // Each step takes the first declared node with no edges left into it; none left means a cycle.
            let Some(next) = (0..count).find(|&i| !done[i] && incoming[i] == 0) else {
                self.errors
                    .push("the nodes' accesses form a cycle".to_string());
                self.order.extend((0..count).filter(|&i| !done[i]));
                break;
            };
            done[next] = true;
            self.order.push(next);
            for e in self.edges.iter().filter(|e| e.0 == next) {
                incoming[e.1] -= 1;
            }
        }
        self.mark_live(sinks);
    }

    /// Names: every one a node uses is a resource; a node names each once; no two nodes share a name.
    fn check_names(&mut self) {
        // Names: every one a node uses is a resource; a node names each once.
        for n in &self.nodes {
            for name in n.reads.iter().chain(&n.writes) {
                if self.resources.iter().all(|r| r.name != *name) {
                    self.errors
                        .push(format!("{}: no resource `{name}`", n.name));
                }
            }
            let mut seen = BTreeSet::new();
            for name in n
                .reads
                .iter()
                .chain(&n.writes)
                .filter(|name| self.resources.iter().any(|r| r.name == **name))
            {
                if (n.reads.iter().filter(|r| *r == name).count() > 1
                    || n.writes.iter().filter(|w| *w == name).count() > 1)
                    && seen.insert(*name)
                {
                    self.errors
                        .push(format!("{}: lists `{name}` twice", n.name));
                }
            }
        }
        if self
            .nodes
            .iter()
            .map(|n| n.name)
            .collect::<BTreeSet<_>>()
            .len()
            != self.nodes.len()
        {
            let mut seen = BTreeSet::new();
            for n in &self.nodes {
                if !seen.insert(n.name) {
                    self.errors
                        .push(format!("two nodes are named `{}`", n.name));
                }
            }
        }
    }

    /// Live: the composite, the cached nodes (their results outlive the frame), the writers of the sinks, and every
    /// writer what is live reads.
    fn mark_live(&mut self, sinks: &[&str]) {
        let count = self.nodes.len();
        // Live: the composite, the cached nodes (their results outlive the
        // frame), the writers of the sinks, and every writer what is live reads.
        let mut live = vec![false; count];
        let history = |n: &Node| {
            n.writes.iter().any(|w| {
                self.resources
                    .iter()
                    .any(|r| r.name == *w && r.lifetime == Lifetime::History)
            })
        };
        // A program's passes run when its plan says, writing what outlives the frame.
        let mut stack: Vec<usize> = (0..count)
            .filter(|&i| {
                self.nodes[i].cached
                    || matches!(self.nodes[i].step, Step::Composite | Step::Program(_))
                    || history(&self.nodes[i])
            })
            .collect();
        for sink in sinks {
            if let Some(i) = self
                .order
                .iter()
                .rev()
                .copied()
                .find(|&i| self.nodes[i].writes.contains(sink))
            {
                stack.push(i);
            }
        }
        while let Some(i) = stack.pop() {
            // A node becomes live once, and the writers of what it reads become live in turn.
            if std::mem::replace(&mut live[i], true) {
                continue;
            }
            stack.extend(
                self.edges
                    .iter()
                    .filter(|e| e.1 == i && matches!(e.2, Edge::Data(_)))
                    .map(|e| e.0),
            );
        }
        self.live = live;
    }

    /// Writes nothing reads: `(node, resource)`, for the graph command's notes.
    pub fn unread(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            for w in &n.writes {
                let Some(r) = self.resource(w) else { continue };
                if self.resources[r].lifetime != Lifetime::Transient {
                    continue;
                }
                if !self.edges.iter().any(|e| e.0 == i && e.2 == Edge::Data(r)) {
                    out.push((n.name, *w));
                }
            }
        }
        out
    }

    /// The first and last position in `order` of the live nodes that use
    /// resource `r` (none if no live node does).
    pub fn lifetime(&self, r: usize) -> Option<(usize, usize)> {
        let name = self.resources[r].name;
        let uses: Vec<usize> = self
            .order
            .iter()
            .enumerate()
            .filter(|&(_, &i)| {
                self.live[i]
                    && (self.nodes[i].reads.contains(&name) || self.nodes[i].writes.contains(&name))
            })
            .map(|(p, _)| p)
            .collect();
        Some((*uses.first()?, *uses.last()?))
    }

    /// How resource `r` is shown unless told otherwise: the investigation's
    /// choice (`SceneShading::shows`), or what its format suggests.
    pub fn view_of(&self, r: usize) -> (Show, crate::utility::inset::ImageParams) {
        let resource = &self.resources[r];
        self.shows
            .iter()
            .find(|(name, _)| *name == resource.name)
            .and_then(|(_, spec)| parse_view(spec).ok())
            .map(|(show, params)| {
                (
                    show.unwrap_or_else(|| default_show(&resource.shape)),
                    params,
                )
            })
            .unwrap_or_else(|| (default_show(&resource.shape), Default::default()))
    }

    /// The node `name` and resource `resource` of an inspector key
    /// (`<node>.<resource>`): the node must write or read it.
    pub fn inspected(&self, key: &str) -> Result<(usize, usize), String> {
        let (node, resource) = key
            .rsplit_once('.')
            .ok_or_else(|| format!("`{key}`: expected <node>.<resource>"))?;
        let n = self.node(node).ok_or_else(|| {
            format!(
                "`{key}`: no node `{node}` (nodes: {})",
                self.nodes
                    .iter()
                    .map(|n| n.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
        let r = self
            .resource(resource)
            .ok_or_else(|| format!("`{key}`: no resource `{resource}`"))?;
        if resource == "frame" {
            return Err(format!(
                "`{key}`: the frame is what the viewer shows; inspect `hdr` or `overlay`"
            ));
        }
        if !self.nodes[n].writes.contains(&self.resources[r].name)
            && !self.nodes[n].reads.contains(&self.resources[r].name)
        {
            return Err(format!(
                "`{key}`: {node} neither reads nor writes {resource} (it writes {})",
                self.nodes[n].writes.join(", ")
            ));
        }
        Ok((n, r))
    }

    /// The node right after which resource `name` holds what the frame made
    /// of it: its last live writer that runs every frame (later readers may
    /// discard it, as the overlay does the depth), else (a resource only a
    /// cached node writes) its last live reader.
    pub fn last_user(&self, name: &str) -> Option<usize> {
        let last = |pick: &dyn Fn(&Node) -> bool| {
            self.order
                .iter()
                .rev()
                .copied()
                .find(|&i| self.live[i] && pick(&self.nodes[i]))
        };
        last(&|n: &Node| !n.cached && n.writes.contains(&name))
            .or_else(|| last(&|n: &Node| n.reads.contains(&name) || n.writes.contains(&name)))
    }

    /// What the DAG view shows on node `i`: the first image it writes (a
    /// texture or a volume: an update pass's volume, not its bookkeeping
    /// buffer), else its first write, else (a node that writes only the
    /// frame) what it reads.
    pub fn result_of(&self, i: usize) -> Option<&'static str> {
        let n = &self.nodes[i];
        let image = |name: &&'static str| {
            self.resource(name).is_some_and(|r| {
                !matches!(
                    self.resources[r].shape,
                    Shape::Buffer { .. } | Shape::UpdateBuffer | Shape::Bytes { .. }
                )
            })
        };
        n.writes
            .iter()
            .copied()
            .filter(|r| *r != "frame")
            .find(|r| image(r))
            .or_else(|| {
                n.writes
                    .iter()
                    .chain(&n.reads)
                    .copied()
                    .find(|r| *r != "frame")
            })
    }

    /// The graph as text: the nodes in order, then the resources.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (p, &i) in self.order.iter().enumerate() {
            let n = &self.nodes[i];
            let state = if !self.live[i] {
                " (culled)"
            } else if n.cached {
                " (when its inputs change)"
            } else {
                ""
            };
            let _ = writeln!(out, "{p:2} {}{state}", n.name);
            if !n.reads.is_empty() {
                let _ = writeln!(out, "     reads  {}", n.reads.join(", "));
            }
            if !n.writes.is_empty() {
                let _ = writeln!(out, "     writes {}", n.writes.join(", "));
            }
        }
        let _ = writeln!(out, "resources:");
        let width = self
            .resources
            .iter()
            .map(|r| r.name.len())
            .max()
            .unwrap_or(0);
        for (r, resource) in self.resources.iter().enumerate() {
            let life = match self.lifetime(r) {
                Some((a, b)) => format!("nodes {a}..{b}"),
                None => "unused".to_string(),
            };
            let _ = writeln!(
                out,
                "  {:width$}  {:10} {}; {life}",
                resource.name,
                resource.lifetime.name(),
                resource.shape.describe()
            );
        }
        for (node, resource) in self.unread() {
            let _ = writeln!(
                out,
                "note: {node} writes `{resource}`, which nothing after it reads (an image kind or the inspector may)"
            );
        }
        out
    }

    /// The graph in Graphviz's language.
    pub fn dot(&self) -> String {
        let mut out = String::from("digraph frame {\n  rankdir=LR;\n");
        for &i in &self.order {
            let style = if self.live[i] {
                ""
            } else {
                ", style=dashed"
            };
            let _ = writeln!(
                out,
                "  n{i} [label=\"{}\", shape=box{style}];",
                self.nodes[i].name
            );
        }
        for (r, resource) in self.resources.iter().enumerate() {
            let _ = writeln!(
                out,
                "  r{r} [label=\"{}\\n{}\", shape=ellipse];",
                resource.name,
                resource.lifetime.name()
            );
        }
        for (i, n) in self.nodes.iter().enumerate() {
            for name in &n.reads {
                if let Some(r) = self.resource(name) {
                    let _ = writeln!(out, "  r{r} -> n{i};");
                }
            }
            for name in &n.writes {
                if let Some(r) = self.resource(name) {
                    let _ = writeln!(out, "  n{i} -> r{r};");
                }
            }
        }
        out.push_str("}\n");
        out
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "nodes": self.order.iter().map(|&i| {
                let n = &self.nodes[i];
                serde_json::json!({"name": n.name, "reads": n.reads, "writes": n.writes, "timing": n.timing, "cached": n.cached, "live": self.live[i]})
            }).collect::<Vec<_>>(),
            "resources": self.resources.iter().enumerate().map(|(r, res)| serde_json::json!({"name": res.name, "lifetime": res.lifetime.name(), "shape": res.shape.describe(), "uses": self.lifetime(r)})).collect::<Vec<_>>(),
            // What flows from node to node: the writer, the reader, the resource.
            "edges": self.edges.iter().filter_map(|&(a, b, e)| match e {
                Edge::Data(r) => Some(serde_json::json!({"from": self.nodes[a].name, "to": self.nodes[b].name, "resource": self.resources[r].name})),
                Edge::Order(_) => None,
            }).collect::<Vec<_>>(),
            "errors": self.errors,
        })
    }
}

#[cfg(test)]
mod tests;
