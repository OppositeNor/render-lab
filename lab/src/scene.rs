//! The lab's scenes (the study room, and hills of terrain), their
//! ObjectData records, and CPU mirrors of the scene math in
//! packages/render_lab/shaders/common.wgsl. The mirrors drive picking and an
//! investigation's CPU references; a selftest compares them with the GPU
//! versions.
//!
//! A scene is named by its `SceneId` and described by the resource
//! `render_lab.scene/<key>` (packages/render_lab/scenes/*.toml): its objects, its light, and its
//! lighting constants. An investigation says which scene each of its
//! demonstrations shows (`Investigation::demo_scene`), and the renderer
//! switches to it when a frame needs it.
//!
//! Coordinates: right-handed, +Y up, metres. Some engines are left-handed, +Z up,
//! and use centimetres.

use crate::layout::ObjectData;
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};

pub const SHAPE_PLANE: u32 = 0;
pub const SHAPE_BOX: u32 = 1;
pub const SHAPE_SPHERE: u32 = 2;
pub const SHAPE_PANEL: u32 = 3;
/// The Utah teapot's triangles (src/mesh.rs); local bounds are its box.
pub const SHAPE_MESH: u32 = 4;
/// The lab's terrain heightfield (src/terrain.rs); local bounds are its box.
pub const SHAPE_TERRAIN: u32 = 5;
/// How far along a shadow ray the terrain starts testing itself, past the
/// neighbouring triangles its smooth normals lean over (metres).
pub const TERRAIN_SELF_SHADOW_BIAS: f32 = 0.03;
pub const NO_HIT: u32 = u32::MAX;
pub const PI: f32 = std::f32::consts::PI;

pub mod ids {
    pub const FLOOR: usize = 0;
    pub const BACK_WALL: usize = 1;
    pub const LEFT_WALL: usize = 2;
    pub const RIGHT_WALL: usize = 3;
    pub const PANEL: usize = 4;
    pub const SPHERE: usize = 5;
    pub const BOX: usize = 6;
    pub const SMALL_BOX: usize = 7;
    pub const TEAPOT: usize = 8;
}

/// One of the lab's scenes, by its key: the lab's own by theirs
/// (`"study-room"`, the resource `render_lab.scene/study-room`), another
/// package's by its resource's full key (`"<package>.scene/<name>"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SceneId(&'static str);

/// The lab's scenes' resources: `render_lab.scene/<key>`.
const SCENE_PREFIX: &str = "render_lab.scene/";

impl SceneId {
    pub const STUDY_ROOM: SceneId = SceneId("study-room");
    pub const TERRAIN: SceneId = SceneId("terrain");
    /// An empty scene, for a view that draws only its own pictures (src/view.rs).
    pub const CANVAS: SceneId = SceneId("canvas");

    pub fn key(self) -> &'static str {
        self.0
    }

    /// The scene with this key, if its package declares it: the lab's
    /// `scene/<key>`, or the resource a full key names.
    pub fn find(key: &str) -> Option<SceneId> {
        crate::resources::find(
            &SceneId(Box::leak(key.to_string().into_boxed_str())).resource_key(),
        )?;
        static FOUND: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut found = FOUND.lock().unwrap();
        let key = match found.iter().find(|k| **k == key) {
            Some(k) => *k,
            None => {
                let k: &'static str = Box::leak(key.to_string().into_boxed_str());
                found.push(k);
                k
            }
        };
        Some(SceneId(key))
    }

    /// The scene a resource's full key names (`render_lab.scene/terrain`, `<package>.scene/<name>`).
    pub fn from_resource(id: &str) -> Option<SceneId> {
        match id.strip_prefix(SCENE_PREFIX) {
            Some(key) => SceneId::find(key),
            None if id.contains(".scene/") => SceneId::find(id),
            None => None,
        }
    }

    /// Its resource's full key.
    pub fn resource_key(self) -> String {
        if self.0.contains('.') {
            self.0.to_string()
        } else {
            format!("{SCENE_PREFIX}{}", self.0)
        }
    }

    /// The package that declares it, whose text its `title-text` names.
    fn package(self) -> &'static str {
        self.0
            .split_once('.')
            .map_or("render_lab", |(package, _)| package)
    }

    /// The scene's name on the viewer's scene tabs, in the current locale.
    pub fn title(self) -> &'static str {
        crate::i18n::package_text(self.package(), description(self).title)
    }

    /// The resources the loading step prepares before the scene plays: its
    /// sky, and the teapot, whose BVH the renderer binds in every scene.
    pub fn resources(self) -> &'static [&'static str] {
        &["render_lab.environment", "render_lab.teapot"]
    }

    /// Whether a camera at `eye` sees the scene from where it is meant to
    /// be seen (inside the room's walls, above the hills).
    pub fn camera_clear(self, eye: Vec3) -> bool {
        match description(self).camera_clear {
            CameraClear::Above(height) => eye.y > height,
            CameraClear::Room(margin) => Scene::inside_room(eye, margin),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SceneObject {
    pub name: &'static str,
    pub shape: u32,
    pub local_center: Vec3,
    pub local_extent: Vec3,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub albedo: Vec3,
    pub roughness: f32,
    pub emissive: Vec3,
    pub emissive_strength: f32,
    /// Words an investigation reads for its own flags of the object (`tags = ["…"]`).
    pub tags: Vec<&'static str>,
    /// The viewer may move it (`movable = true`): its place, its turn about +Y, and its size are values
    /// (src/entity.rs), in a frame of an investigation that follows them (`Investigation::movable_objects`).
    pub movable: bool,
}

impl SceneObject {
    pub fn local_to_world(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub center: Vec3,
    pub axis_u: Vec3,
    pub axis_v: Vec3,
    pub color: Vec3,
    pub radiance: f32,
}

impl Light {
    pub fn normal(&self) -> Vec3 {
        self.axis_v.cross(self.axis_u).normalize()
    }
}

/// Lighting constants shared with the shaders through FrameUniforms.
#[derive(Clone, Copy, Debug)]
pub struct Lighting {
    pub light: Light,
    /// The sky's level: the environment (environment.rs) times this.
    pub ambient: Vec3,
    pub f0: f32,
    pub reflection_strength: f32,
    /// GGX reflection rays per floor pixel.
    pub ggx_samples: u32,
    pub exposure: f32,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub id: SceneId,
    pub objects: Vec<SceneObject>,
    pub lighting: Lighting,
}

fn deg(v: f32) -> f32 {
    v.to_radians()
}

/// Where a camera sees a scene from (`camera-clear`).
#[derive(Clone, Copy, Debug)]
enum CameraClear {
    /// Inside the study room's walls, this far clear of them.
    Room(f32),
    /// Above this height.
    Above(f32),
}

/// A scene as its resource describes it, read once.
struct Description {
    scene: Scene,
    /// The text key of its name.
    title: &'static str,
    camera_clear: CameraClear,
}

/// The scenes read so far, by key; a live reload of a scene clears it and they are read again.
static SCENES: std::sync::Mutex<
    Option<std::collections::HashMap<&'static str, &'static Description>>,
> = std::sync::Mutex::new(None);

/// Forgets every scene description read so far: a changed scene resource is read again on its next use.
pub fn invalidate() {
    *SCENES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn description(id: SceneId) -> &'static Description {
    let mut scenes = SCENES.lock().unwrap_or_else(|e| e.into_inner());
    let scenes = scenes.get_or_insert_with(std::collections::HashMap::new);
    if let Some(d) = scenes.get(id.0) {
        return d;
    }
    let resource = id.resource_key();
    let text =
        crate::script::data::resource_toml(&resource).unwrap_or_else(|e| panic!("{resource}: {e}"));
    let d: &'static Description = Box::leak(Box::new(
        read_scene(id, &text).unwrap_or_else(|e| panic!("{resource}: {e:#}")),
    ));
    scenes.insert(id.0, d);
    d
}

/// Checks a scene's resource and contents without caching it: a reload validates a changed scene before it lets
/// the descriptions be read again.
pub fn check(id: SceneId) -> anyhow::Result<()> {
    let resource = id.resource_key();
    let text = crate::script::data::resource_toml(&resource)
        .map_err(|e| anyhow::anyhow!("{resource}: {e}"))?;
    check_text(id, &text).map_err(|e| anyhow::anyhow!("{resource}: {e:#}"))
}

/// `check`, on a scene resource's text a caller already has (an edited TOML scene, before it is committed).
pub fn check_text(id: SceneId, text: &str) -> anyhow::Result<()> {
    read_scene(id, text).map(|_| ())
}

/// `check`, on a scene resource's raw **source** (a `.lam` document or TOML): it is converted the way the lab
/// reads it before it is parsed.
pub fn check_source(id: SceneId, source: &str) -> anyhow::Result<()> {
    let resource = id.resource_key();
    let text = crate::script::data::resource_toml_text(&resource, source)
        .map_err(|e| anyhow::anyhow!("{resource}: {e}"))?;
    check_text(id, &text)
}

/// A number as Rust would read its literal: TOML's float, shortest decimal
/// first, read as an f32 (so `0.16` is the f32 nearest 0.16).
pub fn number(value: &toml_edit::Value) -> anyhow::Result<f32> {
    match value {
        toml_edit::Value::Float(f) => Ok(f.value().to_string().parse()?),
        toml_edit::Value::Integer(i) => Ok(*i.value() as f32),
        _ => anyhow::bail!("expected a number, found {value:?}"),
    }
}

fn vec3(value: &toml_edit::Value) -> anyhow::Result<Vec3> {
    let a = value
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| anyhow::anyhow!("expected [x, y, z], found {value:?}"))?;
    Ok(Vec3::new(
        number(a.get(0).unwrap())?,
        number(a.get(1).unwrap())?,
        number(a.get(2).unwrap())?,
    ))
}

/// `s` kept for the program's life (a scene's names and tags).
fn leak_str(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// The value `key` of `table`, which must be there.
fn table_value(table: &toml_edit::Table, key: &str) -> anyhow::Result<toml_edit::Value> {
    table
        .get(key)
        .and_then(|i| i.as_value())
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("`{key}` is missing"))
}

fn read_scene(id: SceneId, text: &str) -> anyhow::Result<Description> {
    use anyhow::{Context, bail};
    let document = toml_edit::Document::parse(text.to_string())?;
    let root = document.as_table();
    let (leak, value) = (leak_str, table_value);
    let title = leak(
        value(root, "title-text")?
            .as_str()
            .context("`title-text` is a text key")?,
    );
    let clear = value(root, "camera-clear")?;
    let clear = clear
        .as_inline_table()
        .context("`camera-clear` is { room-margin = … } or { above = … }")?;
    let camera_clear = match (clear.get("room-margin"), clear.get("above")) {
        (Some(m), None) => CameraClear::Room(number(m)?),
        (None, Some(h)) => CameraClear::Above(number(h)?),
        _ => bail!("`camera-clear` is {{ room-margin = … }} or {{ above = … }}"),
    };
    let mut objects = Vec::new();
    for table in root
        .get("object")
        .and_then(|o| o.as_array_of_tables())
        .context("a scene has `[[object]]` tables")?
    {
        objects.push(read_object(table)?);
    }
    let lighting = read_lighting(root, &objects)?;
    // Investigations name the study room's objects by index.
    if id == SceneId::STUDY_ROOM {
        let names = [
            "floor",
            "back wall",
            "left wall",
            "right wall",
            "emissive panel",
            "sphere",
            "rotated box",
            "small box",
            "teapot",
        ];
        let found: Vec<&str> = objects.iter().map(|o| o.name).collect();
        if found != names {
            bail!(
                "the study room's objects are {names:?}, in the order of `scene::ids`; found {found:?}"
            );
        }
    }
    objects.shrink_to_fit();
    Ok(Description {
        scene: Scene {
            id,
            objects,
            lighting,
        },
        title,
        camera_clear,
    })
}

/// An `[[object]]` of a scene: its name, shape, place, turn, size, bounds, material, tags, and whether it moves.
fn read_object(table: &toml_edit::Table) -> anyhow::Result<SceneObject> {
    use anyhow::{Context, bail};
    let (leak, value) = (leak_str, table_value);
    let name = leak(
        value(table, "name")?
            .as_str()
            .context("`name` is a string")?,
    );
    let at = |e: anyhow::Error| e.context(format!("object `{name}`"));
    let shape_name = value(table, "shape").map_err(at)?;
    let shape = match shape_name.as_str() {
        Some("plane") => SHAPE_PLANE,
        Some("box") => SHAPE_BOX,
        Some("sphere") => SHAPE_SPHERE,
        Some("panel") => SHAPE_PANEL,
        Some("mesh") => SHAPE_MESH,
        Some("terrain") => SHAPE_TERRAIN,
        _ => bail!("object `{name}`: `shape` is plane, box, sphere, panel, mesh, or terrain"),
    };
    let optional = |key: &str, default: Vec3| -> anyhow::Result<Vec3> {
        table
            .get(key)
            .and_then(|i| i.as_value())
            .map(vec3)
            .unwrap_or(Ok(default))
    };
    let translation = optional("translation", Vec3::ZERO).map_err(at)?;
    let rotation = read_rotation(table, translation, name)?;
    // A mesh's and the terrain's bounds are their own.
    let (local_center, local_extent) = local_bounds(table, shape, name)?;
    Ok(SceneObject {
        name,
        shape,
        local_center,
        local_extent,
        translation,
        rotation,
        scale: optional("scale", Vec3::ONE).map_err(at)?,
        albedo: vec3(&value(table, "albedo").map_err(at)?).map_err(at)?,
        roughness: number(&value(table, "roughness").map_err(at)?).map_err(at)?,
        emissive: optional("emissive", Vec3::ZERO).map_err(at)?,
        emissive_strength: table
            .get("emissive-strength")
            .and_then(|i| i.as_value())
            .map(number)
            .unwrap_or(Ok(0.0))
            .map_err(at)?,
        tags: match table.get("tags").and_then(|i| i.as_value()) {
            None => Vec::new(),
            Some(v) => v
                .as_array()
                .context("`tags` is a list of words")
                .map_err(at)?
                .iter()
                .map(|t| t.as_str().map(leak).context("a tag is a word"))
                .collect::<anyhow::Result<_>>()
                .map_err(at)?,
        },
        movable: match table.get("movable").and_then(|i| i.as_value()) {
            None => false,
            Some(v) => v
                .as_bool()
                .context("`movable` is true or false")
                .map_err(at)?,
        },
    })
}

/// An object's `rotation`: about x, y, or z (degrees), or aimed at a point (its y axis toward it).
fn read_rotation(table: &toml_edit::Table, translation: Vec3, name: &str) -> anyhow::Result<Quat> {
    use anyhow::bail;
    let rotation = match table
        .get("rotation")
        .and_then(|i| i.as_value())
        .and_then(|v| v.as_inline_table())
    {
        None => Quat::IDENTITY,
        Some(r) => match (r.get("x"), r.get("y"), r.get("z"), r.get("aim")) {
            (Some(a), None, None, None) => Quat::from_rotation_x(deg(number(a)?)),
            (None, Some(a), None, None) => Quat::from_rotation_y(deg(number(a)?)),
            (None, None, Some(a), None) => Quat::from_rotation_z(deg(number(a)?)),
            (None, None, None, Some(p)) => {
                Quat::from_rotation_arc(Vec3::Y, (vec3(p)? - translation).normalize())
            }
            _ => bail!(
                "object `{name}`: `rotation` is one of {{ x }}, {{ y }}, {{ z }} (degrees) or {{ aim = [x, y, z] }}"
            ),
        },
    };
    Ok(rotation)
}

/// An object's bounds in its own space: a mesh's and the terrain's are their own, others' their `extent`.
fn local_bounds(table: &toml_edit::Table, shape: u32, name: &str) -> anyhow::Result<(Vec3, Vec3)> {
    use anyhow::bail;
    let value = table_value;
    let at = |e: anyhow::Error| e.context(format!("object `{name}`"));
    let (local_center, local_extent) = match shape {
        SHAPE_MESH => {
            let mesh = value(table, "mesh").map_err(at)?;
            if mesh.as_str() != Some("teapot") {
                bail!("object `{name}`: the lab's one mesh is `teapot` (src/mesh.rs)");
            }
            let teapot = crate::mesh::teapot();
            (teapot.local_center(), teapot.local_extent())
        }
        SHAPE_TERRAIN => {
            let terrain = crate::terrain::terrain();
            (terrain.local_center(), terrain.local_extent())
        }
        _ => (
            Vec3::ZERO,
            vec3(&value(table, "extent").map_err(at)?).map_err(at)?,
        ),
    };
    Ok((local_center, local_extent))
}

/// A scene's `[lighting]`: its light (the emissive panel it names), the ambient light, F0, the reflections'
/// strength, the GGX samples, and the exposure.
fn read_lighting(root: &toml_edit::Table, objects: &[SceneObject]) -> anyhow::Result<Lighting> {
    use anyhow::Context;
    let value = table_value;
    let lighting = root
        .get("lighting")
        .and_then(|l| l.as_table())
        .context("a scene has `[lighting]`")?;
    let light_name = value(lighting, "light")?;
    let panel = objects
        .iter()
        .find(|o| Some(o.name) == light_name.as_str())
        .with_context(|| format!("`[lighting] light`: no object {light_name:?}"))?;
    let light = Light {
        center: panel.translation,
        axis_u: panel.rotation * Vec3::new(panel.local_extent.x, 0.0, 0.0),
        axis_v: panel.rotation * Vec3::new(0.0, 0.0, panel.local_extent.z),
        color: panel.emissive,
        radiance: panel.emissive_strength,
    };
    let lighting = Lighting {
        light,
        ambient: Vec3::splat(number(&value(lighting, "ambient")?)?),
        f0: number(&value(lighting, "f0")?)?,
        reflection_strength: number(&value(lighting, "reflection-strength")?)?,
        ggx_samples: value(lighting, "ggx-samples")?
            .as_integer()
            .filter(|n| *n > 0)
            .context("`ggx-samples` is a whole number")? as u32,
        exposure: number(&value(lighting, "exposure")?)?,
    };
    Ok(lighting)
}

/// The terrain a scene's `[terrain]` table describes (src/terrain.rs).
pub fn terrain_table(id: SceneId) -> anyhow::Result<crate::terrain::TerrainDesc> {
    use anyhow::Context;
    let resource = id.resource_key();
    let document = toml_edit::Document::parse(
        crate::script::data::resource_toml(&resource).map_err(anyhow::Error::msg)?,
    )?;
    let t = document
        .get("terrain")
        .and_then(|t| t.as_table())
        .with_context(|| format!("{resource} has no `[terrain]`"))?;
    let get = |key: &str| {
        t.get(key)
            .and_then(|i| i.as_value())
            .with_context(|| format!("{resource}: `[terrain] {key}` is missing"))
    };
    let half = get("half-size")?
        .as_array()
        .filter(|a| a.len() == 2)
        .context("`half-size` is [x, z]")?;
    let perlin = get("perlin")?
        .as_inline_table()
        .context("`perlin` is { seed, octaves, frequency }")?;
    let int = |v: Option<&toml_edit::Value>, key: &str| {
        v.and_then(|v| v.as_integer())
            .filter(|n| *n >= 0)
            .with_context(|| format!("{resource}: `{key}` is a whole number"))
    };
    Ok(crate::terrain::TerrainDesc {
        resolution: int(Some(get("resolution")?), "resolution")? as u32,
        half_size: Vec2::new(number(half.get(0).unwrap())?, number(half.get(1).unwrap())?),
        height: number(get("height")?)?,
        source: crate::terrain::HeightSource {
            seed: int(perlin.get("seed"), "seed")? as u64,
            octaves: int(perlin.get("octaves"), "octaves")? as u32,
            frequency: number(perlin.get("frequency").context("`frequency` is missing")?)?,
        },
    })
}

impl Scene {
    /// Whether a point is inside the study room's walls, `margin` metres clear
    /// of them (its front is open, and it has no ceiling).
    pub fn inside_room(p: Vec3, margin: f32) -> bool {
        p.x.abs() < 3.0 - margin && p.z > -3.0 + margin && p.y > margin
    }

    /// The scene its resource describes.
    pub fn build(id: SceneId) -> Scene {
        description(id).scene.clone()
    }

    pub fn study_room() -> Scene {
        Scene::build(SceneId::STUDY_ROOM)
    }

    /// The index of the object named `name` (its `ObjectData::object_index`).
    pub fn index(&self, name: &str) -> Option<usize> {
        self.objects.iter().position(|o| o.name == name)
    }

    /// The object named `name`.
    pub fn object(&self, name: &str) -> Option<&SceneObject> {
        self.objects.iter().find(|o| o.name == name)
    }

    pub fn records(&self) -> Vec<ObjectData> {
        self.objects
            .iter()
            .enumerate()
            .map(|(i, o)| object_record(o, i as u32))
            .collect()
    }
}

/// The standard bound of a transformed box (Arvo, "Transforming Axis-Aligned
/// Bounding Boxes", Graphics Gems, 1990): transform the centre, and build the
/// new extent from absolute matrix terms. With column vectors the extent's
/// component i is sum_j |M[i][j]| * extent_j.
pub fn transform_box(m: Mat4, center: Vec3, extent: Vec3) -> (Vec3, Vec3) {
    let a = Mat3::from_mat4(m);
    let world_center = m.transform_point3(center);
    let abs = Mat3::from_cols(a.x_axis.abs(), a.y_axis.abs(), a.z_axis.abs());
    (world_center, abs * extent)
}

pub fn object_record(o: &SceneObject, index: u32) -> ObjectData {
    let m = o.local_to_world();
    let inv = m.inverse();
    let (world_center, world_extent) = transform_box(m, o.local_center, o.local_extent);
    let local_radius = if o.shape == SHAPE_SPHERE {
        o.local_extent.x
    } else {
        o.local_extent.length()
    };
    // The bounding sphere's radius scales by the longest basis vector, then is
    // clamped to the new box's half diagonal.
    let a = Mat3::from_mat4(m);
    let max_axis = a
        .x_axis
        .length()
        .max(a.y_axis.length())
        .max(a.z_axis.length());
    let radius = (local_radius * max_axis).min(world_extent.length());
    ObjectData {
        local_to_world: m.to_cols_array_2d(),
        world_to_local: inv.to_cols_array_2d(),
        local_center: o.local_center.to_array(),
        bounding_radius: radius,
        local_extent: o.local_extent.to_array(),
        object_index: index,
        world_center: world_center.to_array(),
        shape_kind: o.shape,
        world_extent: world_extent.to_array(),
        _pad0: 0.0,
        albedo_roughness: [o.albedo.x, o.albedo.y, o.albedo.z, o.roughness],
        emissive: [
            o.emissive.x,
            o.emissive.y,
            o.emissive.z,
            o.emissive_strength,
        ],
    }
}

// ---------------------------------------------------------------------------
// CPU mirrors of common.wgsl

fn m4(o: &[[f32; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(o)
}

pub fn normal_to_world(o: &ObjectData, n_local: Vec3) -> Vec3 {
    (Mat3::from_mat4(m4(&o.world_to_local)).transpose() * n_local).normalize()
}

pub fn occludes_light(o: &ObjectData) -> bool {
    o.shape_kind == SHAPE_BOX
        || o.shape_kind == SHAPE_SPHERE
        || o.shape_kind == SHAPE_MESH
        || o.shape_kind == SHAPE_TERRAIN
}

pub fn intersect_object(o: &ObjectData, ro: Vec3, rd: Vec3, t_max: f32) -> Option<(f32, Vec3)> {
    let w2l = m4(&o.world_to_local);
    let lo = w2l.transform_point3(ro);
    let ld = w2l.transform_vector3(rd);
    let c = Vec3::from(o.local_center);
    let e = Vec3::from(o.local_extent);
    match o.shape_kind {
        SHAPE_SPHERE => {
            // A sphere: the ray's quadratic; the nearer root ahead of the origin, else the farther (from inside).
            let oc = lo - c;
            let a = ld.dot(ld);
            let b = oc.dot(ld);
            let k = oc.dot(oc) - e.x * e.x;
            let disc = b * b - a * k;
            if disc < 0.0 {
                return None;
            }
            let s = disc.sqrt();
            let mut t = (-b - s) / a;
            if t < 1e-4 {
                t = (-b + s) / a;
            }
            if t < 1e-4 || t >= t_max {
                return None;
            }
            Some((t, normal_to_world(o, (lo + ld * t - c) / e.x)))
        }
        SHAPE_BOX => {
            // A box: each axis's slab entry and exit; the hit is the last entry, or the first exit from inside.
            let safe = Vec3::select(ld.abs().cmplt(Vec3::splat(1e-9)), Vec3::splat(1e-9), ld);
            let inv = Vec3::ONE / safe;
            let t0 = (c - e - lo) * inv;
            let t1 = (c + e - lo) * inv;
            let tn3 = t0.min(t1);
            let tf3 = t0.max(t1);
            let tn = tn3.x.max(tn3.y).max(tn3.z);
            let tf = tf3.x.min(tf3.y).min(tf3.z);
            if tf < tn {
                return None;
            }
            let t = if tn > 1e-4 {
                tn
            } else {
                tf
            };
            if t < 1e-4 || t >= t_max {
                return None;
            }
            // The face hit is the axis along which the point is farthest out, in the box's own units.
            let p = (lo + ld * t - c) / e;
            let a = p.abs();
            let n_local = if a.x >= a.y && a.x >= a.z {
                Vec3::new(p.x.signum(), 0.0, 0.0)
            } else if a.y >= a.z {
                Vec3::new(0.0, p.y.signum(), 0.0)
            } else {
                Vec3::new(0.0, 0.0, p.z.signum())
            };
            Some((t, normal_to_world(o, n_local)))
        }
        SHAPE_MESH => {
            let (t, n_local) = crate::mesh::teapot().intersect(lo, ld, t_max)?;
            // The mesh is open (lid gap, spout): face the normal toward the ray.
            let n = normal_to_world(o, n_local);
            Some((
                t,
                if n.dot(rd) > 0.0 {
                    -n
                } else {
                    n
                },
            ))
        }
        SHAPE_TERRAIN => {
            let (t, n_local) = crate::terrain::terrain().intersect(lo, ld, t_max)?;
            let n = normal_to_world(o, n_local);
            Some((
                t,
                if n.dot(rd) > 0.0 {
                    -n
                } else {
                    n
                },
            ))
        }
        _ => {
            // Anything else is a plane at the centre's height, bounded by its extent in x and z, facing the ray.
            if ld.y.abs() < 1e-9 {
                return None;
            }
            let t = (c.y - lo.y) / ld.y;
            if t < 1e-4 || t >= t_max {
                return None;
            }
            let p = lo + ld * t;
            if (p.x - c.x).abs() > e.x || (p.z - c.z).abs() > e.z {
                return None;
            }
            let mut n = normal_to_world(o, Vec3::Y);
            if n.dot(rd) > 0.0 {
                n = -n;
            }
            Some((t, n))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub t: f32,
    pub object: u32,
    pub normal: Vec3,
}

impl Hit {
    pub fn is_hit(&self) -> bool {
        self.object != NO_HIT
    }
}

pub fn trace_scene(objects: &[ObjectData], ro: Vec3, rd: Vec3, t_max: f32, skip: u32) -> Hit {
    let mut hit = Hit {
        t: t_max,
        object: NO_HIT,
        normal: Vec3::Y,
    };
    for (i, o) in objects.iter().enumerate() {
        if i as u32 == skip {
            continue;
        }
        if let Some((t, n)) = intersect_object(o, ro, rd, hit.t) {
            hit = Hit {
                t,
                object: i as u32,
                normal: n,
            };
        }
    }
    hit
}

fn shadowed(objects: &[ObjectData], p: Vec3, dir: Vec3, dist: f32, self_object: u32) -> bool {
    objects.iter().enumerate().any(|(i, o)| {
        // A surface does not shadow itself, except the terrain, whose hills do.
        if (i as u32 == self_object && o.shape_kind != SHAPE_TERRAIN) || !occludes_light(o) {
            return false;
        }
        if o.shape_kind == SHAPE_MESH {
            // Any triangle in range blocks the light, as in shadowed() in common.wgsl.
            let w2l = m4(&o.world_to_local);
            return crate::mesh::teapot().occludes(
                w2l.transform_point3(p),
                w2l.transform_vector3(dir),
                dist,
            );
        }
        if i as u32 == self_object {
            return intersect_object(
                o,
                p + dir * TERRAIN_SELF_SHADOW_BIAS,
                dir,
                dist - TERRAIN_SELF_SHADOW_BIAS,
            )
            .is_some();
        }
        intersect_object(o, p, dir, dist).is_some()
    })
}

pub fn direct_irradiance(
    objects: &[ObjectData],
    lighting: &Lighting,
    p: Vec3,
    n: Vec3,
    self_object: u32,
) -> Vec3 {
    let l = &lighting.light;
    let nl = l.normal();
    let area = 4.0 * l.axis_u.length() * l.axis_v.length();
    let origin = p + n * 2e-3;
    let mut sum = 0.0f32;
    for j in 0..4 {
        for i in 0..4 {
            // The panel light, as a 4 × 4 grid of points: each unshadowed one adds cos × cos / d² of the light.
            let s = l.center
                + l.axis_u * ((i as f32 + 0.5) / 2.0 - 1.0)
                + l.axis_v * ((j as f32 + 0.5) / 2.0 - 1.0);
            let mut w = s - origin;
            let d2 = w.dot(w);
            let d = d2.sqrt();
            w /= d;
            let cos_s = n.dot(w);
            let cos_l = nl.dot(-w);
            if cos_s <= 0.0 || cos_l <= 0.0 {
                continue;
            }
            if shadowed(objects, origin, w, d - 1e-3, self_object) {
                continue;
            }
            sum += cos_s * cos_l / d2;
        }
    }
    l.color * l.radiance * sum * area / 16.0
}

/// The sky along `dir` (common.wgsl's environmentRadiance).
pub fn environment_radiance(lighting: &Lighting, dir: Vec3) -> Vec3 {
    lighting.ambient * crate::environment::radiance(dir)
}

/// WGSL reflect(e1, e2) = e1 - 2 * dot(e2, e1) * e2 (same as HLSL).
pub fn reflect(i: Vec3, n: Vec3) -> Vec3 {
    i - 2.0 * n.dot(i) * n
}

// Reflections and sampling (the CPU side of common.wgsl's reflection section).

/// A visible GGX normal by spherical caps over the bounded range, tangent space
/// (Dupuy & Benyoub 2023; Eto & Tokuyoshi 2023), as importanceSampleVisibleGGX in common.wgsl.
pub fn importance_sample_visible_ggx(e: Vec2, alpha: f32, v: Vec3) -> Vec3 {
    let vh = Vec3::new(alpha * v.x, alpha * v.y, v.z).normalize();
    let phi = 2.0 * PI * e.x;
    let a = alpha.clamp(0.0, 1.0);
    let s = 1.0 + Vec2::new(v.x, v.y).length();
    let (a2, s2) = (a * a, s * s);
    let k = (s2 - a2 * s2) / (s2 + a2 * v.z * v.z);
    let z = 1.0 + (-k * vh.z - 1.0) * e.y;
    let sin_theta = (1.0 - z * z).clamp(0.0, 1.0).sqrt();
    let h = Vec3::new(sin_theta * phi.cos(), sin_theta * phi.sin(), z) + vh;
    Vec3::new(alpha * h.x, alpha * h.y, h.z.max(0.0)).normalize()
}

pub fn tangent_basis(n: Vec3) -> [Vec3; 3] {
    let up = if n.y.abs() < 0.99 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let t = up.cross(n).normalize();
    [t, n.cross(t), n]
}

/// The k-th of `count` Hammersley points (sampleSequence without the per-pixel rotation).
pub fn hammersley(k: u32, count: u32) -> Vec2 {
    Vec2::new(
        (k as f32 + 0.5) / count as f32,
        k.reverse_bits() as f32 * 2.328_306_4e-10,
    )
}

/// A 32-bit integer hash: Wellons' lowbias32 ("Prospecting for Hash
/// Functions", 2018; public domain). Deterministic per input, for jitter
/// and random choices that must not depend on the frames before.
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// A hash's top 24 bits as a float in [0, 1).
pub fn hash_unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The real spherical harmonics of bands 0 and 1 along the unit direction
/// `d`, in the standard order Y00, Y1-1, Y10, Y11 (y, z, x for the band-1
/// terms; Ramamoorthi & Hanrahan, "An Efficient Representation for
/// Irradiance Environment Maps", 2001).
pub fn sh_l1_basis(d: Vec3) -> [f32; 4] {
    [0.282_095, 0.488_603 * d.y, 0.488_603 * d.z, 0.488_603 * d.x]
}

/// The clamped-cosine lobe about `n` in the same basis (the convolution
/// weights pi and 2 pi / 3 of Ramamoorthi & Hanrahan 2001): the dot product of
/// a radiance's coefficients with it is the irradiance at normal `n`.
pub fn sh_l1_cosine_lobe(n: Vec3) -> [f32; 4] {
    let b = sh_l1_basis(n);
    let (a0, a1) = (PI, 2.0 * PI / 3.0);
    [b[0] * a0, b[1] * a1, b[2] * a1, b[3] * a1]
}

/// Karis's analytic environment BRDF fit ("Physically Based Shading on Mobile", 2014), with a grey F0.
pub fn env_brdf_approx(f0: f32, roughness: f32, no_v: f32) -> f32 {
    let c0 = Vec4::new(-1.0, -0.0275, -0.572, 0.022);
    let c1 = Vec4::new(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = (r.x * r.x).min((-9.28 * no_v).exp2()) * r.x + r.y;
    let ab = Vec2::new(-1.04, 1.04) * a004 + Vec2::new(r.z, r.w);
    f0 * ab.x + (50.0 * f0).clamp(0.0, 1.0) * ab.y
}

pub fn tonemap(x: Vec3, exposure: f32) -> Vec3 {
    let x = x * exposure;
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(Vec3::ZERO, Vec3::ONE)
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Display colour (sRGB bytes) of an HDR radiance, as the composite pass computes it.
pub fn display_rgb(radiance: Vec3, exposure: f32) -> [u8; 3] {
    let t = tonemap(radiance, exposure);
    [t.x, t.y, t.z].map(|v| (linear_to_srgb(v) * 255.0 + 0.5) as u8)
}

// ---------------------------------------------------------------------------
// Raster meshes, in each object's local space.

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

pub struct Meshes {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Index range of each object's mesh.
    pub ranges: Vec<std::ops::Range<u32>>,
}

pub fn build_meshes(scene: &Scene) -> Meshes {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut ranges = Vec::new();
    for o in &scene.objects {
        let first = indices.len() as u32;
        let base = vertices.len() as u32;
        let c = o.local_center;
        let e = o.local_extent;
        match o.shape {
            SHAPE_SPHERE => {
                sphere_mesh(o, &mut vertices, &mut indices);
            }
            SHAPE_BOX => {
                box_mesh(o, &mut vertices, &mut indices);
            }
            SHAPE_MESH => {
                for tri in &crate::mesh::teapot().triangles {
                    for (p, n) in [(tri.p0, tri.n0), (tri.p1, tri.n1), (tri.p2, tri.n2)] {
                        indices.push(vertices.len() as u32);
                        vertices.push(Vertex {
                            position: p,
                            normal: n,
                        });
                    }
                }
            }
            SHAPE_TERRAIN => {
                let t = crate::terrain::terrain();
                for j in 0..t.resolution {
                    for i in 0..t.resolution {
                        vertices.push(Vertex {
                            position: t.vertex(i, j).to_array(),
                            normal: t.vertex_normal(i, j).to_array(),
                        });
                    }
                }
                for j in 0..t.cells() {
                    for i in 0..t.cells() {
                        for tri in crate::terrain::Terrain::cell_triangles(i, j) {
                            indices.extend(tri.map(|(x, z)| base + z * t.resolution + x));
                        }
                    }
                }
            }
            _ => {
                for (dx, dz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let p = c + Vec3::new(dx * e.x, 0.0, dz * e.z);
                    vertices.push(Vertex {
                        position: p.to_array(),
                        normal: [0.0, 1.0, 0.0],
                    });
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
        ranges.push(first..indices.len() as u32);
    }
    Meshes {
        vertices,
        indices,
        ranges,
    }
}

/// A sphere of 40 rings by 80 segments.
fn sphere_mesh(o: &SceneObject, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let (c, e) = (o.local_center, o.local_extent);
    let base = vertices.len() as u32;
    let (rings, segments) = (40u32, 80u32);
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let theta = v * PI;
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let phi = u * 2.0 * PI;
            let n = Vec3::new(
                theta.sin() * phi.cos(),
                theta.cos(),
                theta.sin() * phi.sin(),
            );
            vertices.push(Vertex {
                position: (c + n * e.x).to_array(),
                normal: n.to_array(),
            });
        }
    }
    for r in 0..rings {
        for s in 0..segments {
            let a = base + r * (segments + 1) + s;
            let b = a + segments + 1;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
}

/// A box's six faces, each two triangles.
fn box_mesh(o: &SceneObject, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let (c, e) = (o.local_center, o.local_extent);
    for axis in 0..3 {
        for side in [-1.0f32, 1.0] {
            // Each face: its normal along one axis, a tangent and bitangent across it, and its four corners.
            let mut n = Vec3::ZERO;
            n[axis] = side;
            let t = if axis == 0 {
                Vec3::Y
            } else {
                Vec3::X
            };
            let b = n.cross(t);
            let start = vertices.len() as u32;
            for (du, dv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = c + (n + t * du + b * dv) * e;
                vertices.push(Vertex {
                    position: p.to_array(),
                    normal: n.to_array(),
                });
            }
            indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_deterministic_and_spread() {
        assert_eq!(hash_u32(1), hash_u32(1));
        // lowbias32 maps 0 to 0 and is a bijection, so distinct inputs differ.
        assert_eq!(hash_u32(0), 0);
        let values: std::collections::HashSet<u32> = (0..1000).map(hash_u32).collect();
        assert_eq!(values.len(), 1000);
        let mean = (1..=10_000).map(|i| hash_unit(hash_u32(i))).sum::<f32>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.01, "mean {mean}");
        assert!((0..1000).all(|i| (0.0..1.0).contains(&hash_unit(hash_u32(i)))));
    }

    #[test]
    fn resource_key_qualifies_a_short_key() {
        // A short key is the standard package's scene; a qualified one is its package's, unchanged.
        assert_eq!(
            SceneId("study-room").resource_key(),
            "render_lab.scene/study-room"
        );
        assert_eq!(
            SceneId("paper_ddgi.scene/ddgi-room").resource_key(),
            "paper_ddgi.scene/ddgi-room"
        );
    }

    #[test]
    fn sh_cosine_lobe_gives_irradiance() {
        // A constant radiance L has coefficients (L / Y00, 0, 0, 0) = (sqrt(4 pi) L, 0, 0, 0);
        // the irradiance at any normal is then pi L.
        let l = 2.0;
        let radiance = [l * (4.0 * PI).sqrt(), 0.0, 0.0, 0.0];
        for n in [Vec3::Y, Vec3::X, Vec3::new(0.3, -0.5, 0.8).normalize()] {
            let lobe = sh_l1_cosine_lobe(n);
            let e: f32 = radiance.iter().zip(lobe).map(|(a, b)| a * b).sum();
            assert!((e - PI * l).abs() < 1e-3, "{e}");
        }
        // The basis is orthonormal over the sphere: integrate Y1-1 * Y1-1 numerically.
        let mut sum = 0.0;
        let steps = 200;
        for j in 0..steps {
            let theta = (j as f32 + 0.5) / steps as f32 * PI;
            for i in 0..steps * 2 {
                let phi = (i as f32 + 0.5) / (steps * 2) as f32 * 2.0 * PI;
                let d = Vec3::new(
                    theta.sin() * phi.cos(),
                    theta.sin() * phi.sin(),
                    theta.cos(),
                );
                let b = sh_l1_basis(d);
                sum += b[1] * b[1] * theta.sin() * (PI / steps as f32) * (PI / steps as f32);
            }
        }
        assert!((sum - 1.0).abs() < 1e-2, "{sum}");
    }
}
