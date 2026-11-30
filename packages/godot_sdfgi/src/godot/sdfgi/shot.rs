//! The demonstrations of the SDFGI investigation: their files (what each shows
//! by default, in demos/, and every value the dock may set, in values.rs;
//! lab/src/demo.rs reads them); the viewer's Play animations are script/animations.lam.

use lab::demo::Demos;
use lab::shot::ShotState;

lab::demo_enum! {
    pub enum Demo of "the Godot SDFGI investigation" {
        Room => "room",
        Cascades => "cascades",
        Regions => "regions",
        Voxels => "voxels",
        Field => "field",
        Occlusion => "occlusion",
        Light => "light",
        Probes => "probes",
        Maps => "maps",
        Pixel => "pixel",
    }
}

/// The demonstrations' files (demos/; lab/src/demo.rs), with the values they
/// set (values.rs).
pub fn demos() -> &'static Demos {
    static DEMOS: std::sync::OnceLock<Demos> = std::sync::OnceLock::new();
    DEMOS.get_or_init(|| {
        Demos::with_values::<super::values::SdfgiValues>("godot_sdfgi")
            .unwrap_or_else(|e| panic!("{e:#}"))
    })
}

/// A demonstration's starting state, from its file.
pub fn for_demo(demo: Demo) -> ShotState {
    demos().shot_state(demo.id())
}
