// DDGI (Majercik, Guertin, Nowrouzezahrai, and McGuire 2019, "Dynamic Diffuse
// Global Illumination with Ray-Traced Irradiance Fields", JCGT 8(2)): what its
// passes share (the probe grid, the octahedral maps and their atlases, the
// probe rays' directions, the irradiance query of §5.2) and the scene pass that
// shades the room with it. Composed after the scene module (lab/src/shaders.rs),
// so SceneVaryings, SceneOutput, gFrame, gObjects, and common.wgsl are in scope;
// ddgi_passes.wgsl holds the per-frame passes of §4.
//
// Written for the lab from the paper's text alone; where the text gives no formula
// or value, the choice is the lab's own, and says so. The lab's own code (MIT).
// src/paper/ddgi/cpu.rs mirrors it on the CPU, and `selftest` compares the two.

// gShading: the method's parameters (the `///` tags; the lab packs them from the
// shot, lab/src/shader_data.rs). The passes read them here too.
struct DdgiShading {
    /// The probes along x, as a power of two (1: 2, 2: 4, 3: 8; §4.1 uses powers of two per axis).
    /// {@ key=ddgiGridX default=3 range=1,3 unit=index label=grid text=controls-grid_x help=help-ddgiGridX}
    gridX: f32,
    /// The probes along y (up), as a power of two.
    /// {@ key=ddgiGridY default=2 range=1,3 unit=index label=grid text=controls-grid_y help=help-ddgiGridY}
    gridY: f32,
    /// The probes along z, as a power of two.
    /// {@ key=ddgiGridZ default=3 range=1,3 unit=index label=grid text=controls-grid_z help=help-ddgiGridZ}
    gridZ: f32,
    /// n: the rays each probe traces per frame (§4.2; 64 for the paper's largest scenes, Table 1).
    /// {@ key=ddgiRays default=64 range=8,256 unit=index label=ddgi text=controls-rays help=help-ddgiRays}
    rays: f32,
    /// α: the hysteresis of Eq. 1, how much of a texel's old value each frame keeps (0.85 to 0.98 in the paper,
    /// 0.95 in its Fig. 12).
    /// {@ key=ddgiHysteresis default=0.95 range=0,0.99 label=ddgi text=controls-hysteresis help=help-ddgiHysteresis}
    hysteresis: f32,
    /// The exponent of the cosine-power lobe the distances are blended with (§4.4 gives no value; 32 is the lab's).
    /// {@ key=ddgiDepthSharpness default=32 range=1,100 label=ddgi text=controls-depth_sharpness help=help-ddgiDepthSharpness}
    depthSharpness: f32,
    /// Whether the probes update each frame; at 0 they keep what they hold (a baked probe grid).
    /// {@ key=ddgiUpdate default=1 range=0,1 label=ddgi text=controls-update help=help-ddgiUpdate}
    update: f32,
    /// Whether the probe rays' surfels read last frame's probes (§5.3: a bounce a frame); at 0, one bounce.
    /// {@ key=ddgiMultiBounce default=1 range=0,1 label=ddgi text=controls-multi_bounce help=help-ddgiMultiBounce}
    multiBounce: f32,
    /// The query's backface weight (§5.2, first bullet).
    /// {@ key=ddgiBackface default=1 range=0,1 label=weights text=controls-backface help=help-ddgiBackface}
    backface: f32,
    /// The query's visibility weight: Chebyshev's test on the probe's distances (§5.2, third bullet).
    /// {@ key=ddgiVisibility default=1 range=0,1 label=weights text=controls-visibility help=help-ddgiVisibility}
    visibility: f32,
    /// The offset of the point the visibility test is made from, in metres (§5.2, fourth bullet, and Fig. 6; the
    /// value is the lab's). 0 turns it off.
    /// {@ key=ddgiBias default=0.2 range=0,0.6 unit=m label=weights text=controls-bias help=help-ddgiBias}
    bias: f32,
    /// The low-irradiance weighting (§5.2, second bullet): a probe's irradiance below 5% of the display's white reduced.
    /// {@ key=ddgiCrush default=1 range=0,1 label=weights text=controls-crush help=help-ddgiCrush}
    crush: f32,
    /// How much of the probes' indirect light the scene shows (0: direct light only).
    /// {@ key=ddgiIndirect default=1 range=0,1 label=show text=controls-indirect help=help-ddgiIndirect}
    indirect: f32,
    /// How much of the direct light the scene shows (0: indirect light only).
    /// {@ key=ddgiDirect default=1 range=0,1 label=show text=controls-direct help=help-ddgiDirect}
    direct: f32,
    /// How visible the probes are, drawn as spheres coloured by their irradiance in each direction.
    /// {@ key=ddgiShowProbes default=0 range=0,1 label=show text=controls-show_probes help=help-ddgiShowProbes}
    showProbes: f32,
    /// The probe spheres' radius, in metres.
    /// {@ key=ddgiProbeRadius default=0.07 range=0.02,0.3 unit=m label=show text=controls-probe_radius help=help-ddgiProbeRadius}
    probeRadius: f32,
    /// The sun's direction around the vertical, in degrees (0: shining in through the door, along -z).
    /// {@ key=ddgiSunAzimuth default=12 range=-90,90 unit=deg label=light text=controls-sun_azimuth help=help-ddgiSunAzimuth}
    sunAzimuth: f32,
    /// The sun's height above the horizon, in degrees.
    /// {@ key=ddgiSunElevation default=32 range=5,85 unit=deg label=light text=controls-sun_elevation help=help-ddgiSunElevation}
    sunElevation: f32,
    /// The sun's irradiance on a surface facing it.
    /// {@ key=ddgiSunIntensity default=6 range=0,20 label=light text=controls-sun_intensity help=help-ddgiSunIntensity}
    sunIntensity: f32,
    /// Whether the scene shows the lab's path-traced reference instead of DDGI (averaged while nothing moves).
    /// {@ key=ddgiReference default=0 range=0,1 label=show text=controls-reference help=help-ddgiReference}
    reference: f32,
    /// The probe the demonstrations follow (its index; below 0, none).
    /// {@ key=ddgiProbe default=-1 range=-1,511 unit=index label=pick text=controls-probe help=help-ddgiProbe}
    probe: f32,
}
/// {@ shader_data}
@group(1) @binding(0) var<uniform> gShading: DdgiShading;

// The probe grid's box (§4.1): probes at its corners and the vertices between, inside the room's walls
// (cpu.rs `GRID_LO`, `GRID_HI`).
const DDGI_GRID_LO: vec3<f32> = vec3<f32>(-2.7, 0.3, -2.7);
const DDGI_GRID_HI: vec3<f32> = vec3<f32>(2.7, 2.7, 2.7);
// The octahedral maps' interior side, in texels: 8 for irradiance, 16 for distances (§3, p6).
const DDGI_IRRADIANCE_SIDE: i32 = 8;
const DDGI_DISTANCE_SIDE: i32 = 16;
// The most probes per axis (8) the atlases are sized for: shading.toml's images.
const DDGI_MAX_PER_ROW: i32 = 64;
const PROBE_NONE: u32 = 0xffffffffu;

// The probe grid: its counts per axis, its spacing, and its probes' indices and positions.
fn ddgiCounts() -> vec3<i32> {
    let e = vec3<i32>(i32(round(gShading.gridX)), i32(round(gShading.gridY)), i32(round(gShading.gridZ)));
    return vec3<i32>(1) << vec3<u32>(clamp(e, vec3<i32>(1), vec3<i32>(3)));
}

fn ddgiProbeCount() -> u32 {
    let c = ddgiCounts();
    return u32(c.x * c.y * c.z);
}

fn ddgiStep() -> vec3<f32> {
    return (DDGI_GRID_HI - DDGI_GRID_LO) / vec3<f32>(ddgiCounts() - vec3<i32>(1));
}

// The probe index of grid coordinates: x fastest, then y, then z.
fn ddgiIndex(g: vec3<i32>) -> u32 {
    let c = ddgiCounts();
    return u32(g.x + g.y * c.x + g.z * c.x * c.y);
}

fn ddgiCoord(p: u32) -> vec3<i32> {
    let c = ddgiCounts();
    let i = i32(p);
    return vec3<i32>(i % c.x, (i / c.x) % c.y, i / (c.x * c.y));
}

fn ddgiProbePosition(p: u32) -> vec3<f32> {
    return DDGI_GRID_LO + ddgiStep() * vec3<f32>(ddgiCoord(p));
}

// The longest distance a probe stores: 1.5 times the diagonal between neighbouring probes (the lab's choice; the
// paper gives none).
fn ddgiMaxDistance() -> f32 {
    return 1.5 * length(ddgiStep());
}

// ---------------------------------------------------------------------------
// Octahedral maps (Cigolle et al. 2014, Listings 1 and 2): a direction projected
// onto the octahedron |x| + |y| + |z| = 1, its lower half folded over the
// diagonals, gives a point of the square [-1, 1]²; and back.

fn ddgiSignNotZero(v: vec2<f32>) -> vec2<f32> {
    return select(vec2<f32>(-1.0), vec2<f32>(1.0), v >= vec2<f32>(0.0));
}

fn ddgiOctEncode(v: vec3<f32>) -> vec2<f32> {
    let p = v.xy / (abs(v.x) + abs(v.y) + abs(v.z));
    return select(p, (vec2<f32>(1.0) - abs(p.yx)) * ddgiSignNotZero(p), v.z <= 0.0);
}

fn ddgiOctDecode(e: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    if (v.z < 0.0) {
        v = vec3<f32>((vec2<f32>(1.0) - abs(v.yx)) * ddgiSignNotZero(v.xy), v.z);
    }
    return normalize(v);
}

// ---------------------------------------------------------------------------
// The atlases (Fig. 3; the lab's layout): one tile of side + 2 texels per
// probe, its interior framed by a one-texel gutter, the probes x + y·cx in a
// row and z down the rows.

// The atlas texel of a probe's interior texel t (0 to side - 1).
fn ddgiAtlasTexel(p: u32, t: vec2<i32>, side: i32) -> vec2<i32> {
    let c = ddgiCounts();
    let perRow = c.x * c.y;
    let tile = vec2<i32>(i32(p) % perRow, i32(p) / perRow);
    return tile * (side + 2) + vec2<i32>(1) + t;
}

// Which probe and interior texel an atlas texel is (t may be -1 or side: a gutter); PROBE_NONE outside the
// probes' tiles.
struct AtlasPlace {
    probe: u32,
    t: vec2<i32>,
}

fn ddgiAtlasPlace(q: vec2<i32>, side: i32) -> AtlasPlace {
    let c = ddgiCounts();
    let perRow = c.x * c.y;
    let r = q;
    let tile = vec2<i32>(floor(vec2<f32>(r) / f32(side + 2)));
    if (any(r < vec2<i32>(0)) || tile.x >= perRow || tile.y >= c.z) {
        return AtlasPlace(PROBE_NONE, vec2<i32>(0));
    }
    let t = r - tile * (side + 2) - vec2<i32>(1);
    return AtlasPlace(u32(tile.x + tile.y * perRow), t);
}

// The interior texel a gutter texel copies, so that bilinear filtering across a tile's edge reads the texel the
// octahedron continues into: an edge's neighbours mirrored along it, a corner the opposite corner.
fn ddgiGutterSource(t: vec2<i32>, side: i32) -> vec2<i32> {
    let s = side - 1;
    var u = t;
    if (t.x < 0 || t.x > s) {
        // Past the left or right edge: the same edge, the row mirrored.
        u = vec2<i32>(clamp(t.x, 0, s), s - clamp(t.y, 0, s));
        if (t.y < 0 || t.y > s) {
            // A corner: the opposite corner.
            u = vec2<i32>(s - clamp(t.x, 0, s), s - clamp(t.y, 0, s));
        }
    } else if (t.y < 0 || t.y > s) {
        // Past the top or bottom edge: the same edge, the column mirrored.
        u = vec2<i32>(s - t.x, clamp(t.y, 0, s));
    }
    return u;
}

// The direction of a probe's interior texel t: its centre in [-1, 1]², decoded.
fn ddgiTexelDirection(t: vec2<i32>, side: i32) -> vec3<f32> {
    let o = (vec2<f32>(t) + vec2<f32>(0.5)) * (2.0 / f32(side)) - vec2<f32>(1.0);
    return ddgiOctDecode(o);
}

// A probe's map in direction d, filtered bilinearly by hand across its gutter (the GPU's sampler would filter in
// the texture's own precision; this filters in f32, as cpu.rs does).
fn ddgiAtlasSample(atlas: texture_2d<f32>, p: u32, d: vec3<f32>, side: i32) -> vec4<f32> {
    let u = (ddgiOctEncode(d) + vec2<f32>(1.0)) * 0.5;
    let origin = ddgiAtlasTexel(p, vec2<i32>(0), side);
    let x = vec2<f32>(origin) + u * f32(side) - vec2<f32>(0.5);
    let i = vec2<i32>(floor(x));
    let f = x - floor(x);
    let a = textureLoad(atlas, i, 0);
    let b = textureLoad(atlas, i + vec2<i32>(1, 0), 0);
    let c = textureLoad(atlas, i + vec2<i32>(0, 1), 0);
    let e = textureLoad(atlas, i + vec2<i32>(1, 1), 0);
    return mix(mix(a, b, f.x), mix(c, e, f.x), f.y);
}

// ---------------------------------------------------------------------------
// The probe rays' directions (§4.2): a spherical Fibonacci spiral of n points,
// all rotated by the frame's random rotation.

fn ddgiFibonacci(i: f32, n: f32) -> vec3<f32> {
    let golden = sqrt(5.0) * 0.5 + 0.5;
    let k = i * (golden - 1.0);
    let phi = 2.0 * PI * (k - floor(k));
    let cosTheta = 1.0 - (2.0 * i + 1.0) / n;
    let sinTheta = sqrt(clamp(1.0 - cosTheta * cosTheta, 0.0, 1.0));
    return vec3<f32>(cos(phi) * sinTheta, sin(phi) * sinTheta, cosTheta);
}

// ---------------------------------------------------------------------------
// The irradiance query (§5.2, Fig. 6): each probe of the point's cage weighted
// by facing, visibility, and the trilinear weight, its irradiance toward the
// normal reduced where it is very low; the weighted mean of those irradiances.

struct CageProbe {
    probe: u32,
    backface: f32,
    visibility: f32,
    weight: f32,
    trilinear: f32,
    irradiance: vec3<f32>,
}

struct Query {
    irradiance: vec3<f32>,
    probes: array<CageProbe, 8>,
}

// The lab's mean bias (metres) and least variance (m²) of the visibility test: §5.2 asks for a mean- and
// variance-biased Chebyshev test, as variance shadow maps do, and gives no values (cpu.rs `MEAN_BIAS`).
const DDGI_MEAN_BIAS: f32 = 0.02;
const DDGI_MIN_VARIANCE: f32 = 1e-4;
// The share of the range below which a probe's irradiance is reduced (§5.2: 5%); the range is the lab's display range,
// a texel value (E / π, a white surface's radiance) of 1 shown as white (cpu.rs `LOW_IRRADIANCE`).
const DDGI_LOW_IRRADIANCE: f32 = 0.05;

// Chebyshev's one-tailed bound on the share of the probe's rays toward the point that reach `dist`, from the
// texel's two moments, with the lab's biases: 1 up to the biased mean (cpu.rs `chebyshev`).
fn ddgiVisibilityWeight(m: vec2<f32>, dist: f32) -> f32 {
    let variance = max(m.y - m.x * m.x, DDGI_MIN_VARIANCE);
    let mean = m.x + DDGI_MEAN_BIAS;
    if (dist <= mean) {
        return 1.0;
    }
    let beyond = dist - mean;
    return variance / max(variance + beyond * beyond, 1e-12);
}

// A probe's irradiance e (as E / π) whose luminance is below 5% of the range, scaled by its share of that 5% (the lab's curve; §5.2
// names none; cpu.rs `low_irradiance`).
fn ddgiLowIrradiance(e: vec3<f32>) -> vec3<f32> {
    let luminance = dot(e, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (luminance >= DDGI_LOW_IRRADIANCE) {
        return e;
    }
    return e * (max(luminance, 0.0) / DDGI_LOW_IRRADIANCE);
}

// X: the point; n: its normal; wo: toward the viewer (the camera, or the probe a surfel is seen from).
fn ddgiQuery(irradiance: texture_2d<f32>, distance: texture_2d<f32>, X: vec3<f32>, n: vec3<f32>, wo: vec3<f32>) -> Query {
    var q: Query;
    let counts = ddgiCounts();
    let stepSize = ddgiStep();
    let base = clamp(vec3<i32>(floor((X - DDGI_GRID_LO) / stepSize)), vec3<i32>(0), counts - vec3<i32>(1));
    let basePos = DDGI_GRID_LO + stepSize * vec3<f32>(base);
    let alpha = clamp((X - basePos) / stepSize, vec3<f32>(0.0), vec3<f32>(1.0));
    var sum = vec3<f32>(0.0);
    var sumWeight = 0.0;
    for (var i = 0; i < 8; i++) {
        let off = vec3<i32>(i & 1, (i >> 1) & 1, (i >> 2) & 1);
        let p = ddgiIndex(clamp(base + off, vec3<i32>(0), counts - vec3<i32>(1)));
        let P = ddgiProbePosition(p);
        // The test point, moved off the surface along the normal and toward the viewer, half each (the lab's mix).
        let v = X - P + (n + wo) * (0.5 * gShading.bias);
        let dist = length(v);
        let tri = mix(vec3<f32>(1.0) - alpha, alpha, vec3<f32>(off));
        var w = 1.0;
        var back = 1.0;
        if (gShading.backface > 0.5) {
            // Facing: the clamped cosine of the direction to the probe, 0 at the tangent plane and behind it.
            // At the probe itself the direction is the normal's (normalize is undefined at zero).
            let toP = P - X;
            back = max(0.0, dot(select(n, toP / length(toP), length(toP) > 1e-6), n));
            w *= back;
        }
        var vis = 1.0;
        if (gShading.visibility > 0.5) {
            // Chebyshev's bound on the share of the probe's rays toward the point that reach it.
            let m = ddgiAtlasSample(distance, p, select(n, v / dist, dist > 1e-6), DDGI_DISTANCE_SIDE).xy;
            vis = ddgiVisibilityWeight(m, dist);
            w *= vis;
        }
        // A conservative epsilon keeps the weights' sum from zero (p15).
        w = max(1e-6, w) * tri.x * tri.y * tri.z;
        var e = ddgiAtlasSample(irradiance, p, n, DDGI_IRRADIANCE_SIDE).rgb;
        q.probes[i] = CageProbe(p, back, vis, w, tri.x * tri.y * tri.z, e);
        if (gShading.crush > 0.5) {
            e = ddgiLowIrradiance(e);
        }
        sum += w * e;
        sumWeight += w;
    }
    // A texel holds the cosine-weighted mean radiance of its rays, E / π (cpu.rs `irradiance_from_mean`).
    q.irradiance = PI * sum / max(sumWeight, 1e-12);
    return q;
}

// ---------------------------------------------------------------------------
// The sun: a directional light through the door, its shadow traced against the
// room's objects (the lab's light; the paper uses shadow-mapped point and
// directional lights, §5.1).

fn ddgiSunDirection() -> vec3<f32> {
    let az = radians(gShading.sunAzimuth);
    let el = radians(gShading.sunElevation);
    return vec3<f32>(sin(az) * cos(el), sin(el), cos(az) * cos(el));
}

const DDGI_SUN_COLOR: vec3<f32> = vec3<f32>(1.0, 0.93, 0.82);

// The sun's irradiance at p, facing n, shining from l (the scene pass's sun, or the one the probes were baked
// under, gpu.rs `Plan`).
fn ddgiSun(p: vec3<f32>, n: vec3<f32>, object: u32, l: vec3<f32>) -> vec3<f32> {
    let c = dot(n, l);
    if (c <= 0.0) {
        return vec3<f32>(0.0);
    }
    let visible = shadowVisibility(p + n * 2e-3, l, 100.0, object);
    return DDGI_SUN_COLOR * gShading.sunIntensity * c * visible;
}

// ---------------------------------------------------------------------------
// The scene pass: the room lit by the sun and by the probes' indirect light,
// the probes drawn as spheres when shown.

@group(3) @binding(1) var gDdgiIrradiance: texture_2d<f32>;
@group(3) @binding(2) var gDdgiDistance: texture_2d<f32>;
@group(3) @binding(3) var gDdgiReferenceR: texture_2d<f32>;
@group(3) @binding(4) var gDdgiReferenceG: texture_2d<f32>;
@group(3) @binding(5) var gDdgiReferenceB: texture_2d<f32>;

// The nearest probe sphere along the eye's ray before `tMax`: its index and distance (index -1: none).
fn ddgiProbeHit(eye: vec3<f32>, dir: vec3<f32>, tMax: f32) -> vec2<f32> {
    var best = vec2<f32>(-1.0, tMax);
    let r = gShading.probeRadius;
    for (var p = 0u; p < ddgiProbeCount(); p++) {
        let oc = eye - ddgiProbePosition(p);
        let b = dot(oc, dir);
        let h = b * b - dot(oc, oc) + r * r;
        if (h < 0.0) {
            continue;
        }
        let t = -b - sqrt(h);
        if (t > 0.0 && t < best.y) {
            best = vec2<f32>(f32(p), t);
        }
    }
    return best;
}

@fragment
fn ddgiForwardFS(input: SceneVaryings) -> SceneOutput {
    let eye = gFrame.camera.position;
    let X = input.worldPosition;
    let wo = normalize(eye - X);
    let n = eyeSideNormal(input.worldNormal, X, eye);
    let o = gObjects[input.objectIndex];
    let albedo = o.albedoRoughness.rgb;
    let query = ddgiQuery(gDdgiIrradiance, gDdgiDistance, X, n, wo);
    let direct = ddgiSun(X, n, input.objectIndex, ddgiSunDirection()) * gShading.direct;
    var color = albedo / PI * (direct + query.irradiance * gShading.indirect) + o.emissive.rgb * o.emissive.w;
    if (gShading.reference > 0.5) {
        // The path-traced reference's mean at this pixel.
        let pixel = vec2<i32>(input.clip.xy);
        color = vec3<f32>(textureLoad(gDdgiReferenceR, pixel, 0).x, textureLoad(gDdgiReferenceG, pixel, 0).x, textureLoad(gDdgiReferenceB, pixel, 0).x);
    }
    if (gShading.showProbes > 0.0) {
        // A probe sphere in front of the surface: its irradiance in the direction of its normal there.
        let dir = -wo;
        let hit = ddgiProbeHit(eye, dir, length(X - eye));
        if (hit.x >= 0.0) {
            let p = u32(hit.x);
            let s = normalize(eye + dir * hit.y - ddgiProbePosition(p));
            // A white diffuse sphere's radiance under irradiance E is E / π: the texel's own value.
            var sphere = ddgiAtlasSample(gDdgiIrradiance, p, s, DDGI_IRRADIANCE_SIDE).rgb;
            if (i32(gShading.probe) == i32(p)) {
                // The probe the demonstration follows, ringed.
                sphere = mix(sphere, vec3<f32>(1.0, 0.85, 0.2), smoothstep(0.55, 0.35, abs(dot(s, dir))) * 0.8);
            }
            color = mix(color, sphere, gShading.showProbes);
        }
    }
    return SceneOutput(vec4<f32>(color, 1.0), 0xffffffffu);
}
