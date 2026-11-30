//! The demonstrations of the ReSTIR investigation: their files (what each shows
//! by default, in demos/, and every value the dock may set, in values.rs and
//! the shaders' tags; lab/src/demo.rs reads them).

use lab::demo::Demos;
use lab::shot::ShotState;

lab::demo_enum! {
    pub enum Demo of "the ReSTIR investigation" {
        Room => "room",
        Ris => "ris",
        Reservoirs => "reservoirs",
        Reference => "reference",
        Spatial => "spatial",
        Bias => "bias",
        Reuse => "reuse",
        Methods => "methods",
        Toy => "toy",
        Wrs => "wrs",
        Lights => "lights",
        Weights => "weights",
        Params => "params",
        Combine => "combine",
        Rounds => "rounds",
        History => "history",
        Source => "source",
    }
}

/// The demonstrations' files (demos/; lab/src/demo.rs), with the values they set (values.rs).
pub fn demos() -> &'static Demos {
    static DEMOS: std::sync::OnceLock<Demos> = std::sync::OnceLock::new();
    DEMOS.get_or_init(|| {
        Demos::with_values::<super::values::RestirValues>("paper_restir")
            .unwrap_or_else(|e| panic!("{e:#}"))
    })
}

/// A demonstration's starting state, from its file.
pub fn for_demo(demo: Demo) -> ShotState {
    demos().shot_state(demo.id())
}
