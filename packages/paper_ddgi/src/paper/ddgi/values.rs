//! The investigation's values: every number a demonstration, the dock, a
//! timeline, or a story sets, its default, and what it is, as a struct the lab
//! reaches by key (`#[derive(Values)]`, lab/src/values.rs). A field's `label`
//! names the dock group that shows it (controls.rs). The method's parameters
//! (ddgiRays, ddgiHysteresis, the query's weights, …) are declared by their tags
//! in shaders/ddgi_shading.wgsl.

use lab::palette;

#[derive(Clone, Debug, PartialEq, lab::Values, serde::Serialize, serde::Deserialize)]
#[values(package = "paper_ddgi", rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub struct DdgiValues {
    /// X, the point the query demonstrations follow (a click on the scene picks it), along x in metres.
    #[value(default = 0.9, range = -3.0..=3.0, unit = m, text = "controls-point_x", color = palette::SELECTED, label(pick), help = "help-ddgiPointX")]
    pub ddgi_point_x: f32,
    /// X along y (up).
    #[value(default = 0.0, range = 0.0..=3.0, unit = m, text = "controls-point_y", color = palette::SELECTED, label(pick), help = "help-ddgiPointY")]
    pub ddgi_point_y: f32,
    /// X along z.
    #[value(default = 0.9, range = -3.0..=3.0, unit = m, text = "controls-point_z", color = palette::SELECTED, label(pick), help = "help-ddgiPointZ")]
    pub ddgi_point_z: f32,
    /// The surface's normal at X, along x (normalised where it is read).
    #[value(default = 0.0, range = -1.0..=1.0, unit = plain, text = "controls-normal_x", color = palette::SELECTED, label(pick), help = "help-ddgiNormalX")]
    pub ddgi_normal_x: f32,
    /// The normal along y.
    #[value(default = 1.0, range = -1.0..=1.0, unit = plain, text = "controls-normal_y", color = palette::SELECTED, label(pick), help = "help-ddgiNormalY")]
    pub ddgi_normal_y: f32,
    /// The normal along z.
    #[value(default = 0.0, range = -1.0..=1.0, unit = plain, text = "controls-normal_z", color = palette::SELECTED, label(pick), help = "help-ddgiNormalZ")]
    pub ddgi_normal_z: f32,
    /// The seed of the frame's ray rotation; below 0, a new one each frame (the frame's number). A fixed seed traces
    /// the same rays every frame.
    #[value(default = -1.0, range = -1.0..=1000.0, unit = index, text = "controls-seed", color = palette::THEME_ACCENT, label(ddgi), help = "help-ddgiSeed")]
    pub ddgi_seed: f32,
    /// How much of the ceiling and the front wall the camera sees (0: cut away, so the room is seen from outside;
    /// they still stop light).
    #[value(default = 0.0, range = 0.0..=1.0, unit = plain, text = "controls-walls", color = palette::THEME_ACCENT, label(show), help = "help-ddgiWalls")]
    pub ddgi_walls: f32,
    /// The texel of the followed probe's irradiance map the update demonstration follows, across (0 to 7).
    #[value(default = 2.0, range = 0.0..=7.0, unit = index, text = "controls-texel_x", color = palette::SELECTED, label(pick), help = "help-ddgiTexelX")]
    pub ddgi_texel_x: f32,
    /// The texel, down (0 to 7).
    #[value(default = 5.0, range = 0.0..=7.0, unit = index, text = "controls-texel_y", color = palette::SELECTED, label(pick), help = "help-ddgiTexelY")]
    pub ddgi_texel_y: f32,
    /// The octahedral map unfolded around the followed probe (octahedral.rs): 0 the sphere, 1 the octahedron
    /// |x| + |y| + |z| = 1, 2 the square, its lower half folded out over the diagonals.
    #[value(default = 2.0, range = 0.0..=2.0, unit = plain, text = "controls-unfold", color = palette::SELECTED, label(pick), help = "help-ddgiUnfold")]
    pub ddgi_unfold: f32,
    /// What the distance atlas's inset shows (atlas.rs): 0 the mean distance, 1 the mean squared distance, 2 the
    /// standard deviation σ.
    #[value(default = 0.0, range = 0.0..=2.0, unit = index, text = "controls-distance_show", color = palette::THEME_ACCENT, label(show), help = "help-ddgiDistanceShow")]
    pub ddgi_distance_show: f32,
    /// The receiver's distance in the Chebyshev demonstration (script/chebyshev.lam), metres from the probe.
    #[value(default = 1.5, range = 0.0..=3.0, unit = m, text = "controls-chebyshev_t", color = palette::SELECTED, label(chebyshev), help = "help-ddgiChebyshevT")]
    pub ddgi_chebyshev_t: f32,
    /// The sun's direction around the vertical while the probes are frozen (ddgiUpdate 0): the sun they were baked
    /// under, in degrees.
    #[value(default = 12.0, range = -90.0..=90.0, unit = deg, text = "controls-bake_azimuth", color = palette::THEME_ACCENT, label(light), help = "help-ddgiBakeAzimuth")]
    pub ddgi_bake_azimuth: f32,
    /// The baked sun's height above the horizon, in degrees.
    #[value(default = 32.0, range = 5.0..=85.0, unit = deg, text = "controls-bake_elevation", color = palette::THEME_ACCENT, label(light), help = "help-ddgiBakeElevation")]
    pub ddgi_bake_elevation: f32,
}
