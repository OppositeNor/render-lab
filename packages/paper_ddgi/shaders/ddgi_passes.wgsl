// DDGI's per-frame passes (Majercik et al. 2019, §4), as the lab program's
// passes (src/paper/ddgi/gpu.rs), in the paper's order (p8): trace n rays from
// every probe, keeping each hit as a surfel (§4.2); shade the surfels with the
// same routine as the camera's pixels, reading last frame's probes (§4.3); blend
// the shading, and the distances, into each probe's octahedral texels (§4.4,
// Eq. 1); then frame each tile with its gutter (Fig. 3). A last pass evaluates
// the query at points the plan names, for the demonstrations and the selftest.
//
// Each pass binds group 0 (the frame), group 1 (the shading), its command's 16
// words at group 2, and its uses at group 3 (lab/src/program.rs). Words 0 and 1
// are the rays per probe and the probe count; the rest are the pass's own.

@group(2) @binding(0) var<uniform> gDdgiParams: array<vec4<u32>, 4>;

fn ddgiParam(k: u32) -> u32 {
    return gDdgiParams[k / 4u][k % 4u];
}

fn ddgiRayCount() -> u32 {
    return ddgiParam(0u);
}

// The frame's rotation of the rays' spiral (gpu.rs `rotation`): words 3 to 11, column by column.
fn ddgiRotation() -> mat3x3<f32> {
    return mat3x3<f32>(ddgiRotationColumn(0u), ddgiRotationColumn(1u), ddgiRotationColumn(2u));
}

fn ddgiRotationColumn(j: u32) -> vec3<f32> {
    return vec3<f32>(bitcast<f32>(ddgiParam(3u + 3u * j)), bitcast<f32>(ddgiParam(4u + 3u * j)), bitcast<f32>(ddgiParam(5u + 3u * j)));
}

// The sun the probe rays' surfels are lit by (words 12 to 14): the scene's, or while the probes are frozen, the
// one they were baked under (gpu.rs `Plan`).
fn ddgiPassSun() -> vec3<f32> {
    return vec3<f32>(bitcast<f32>(ddgiParam(12u)), bitcast<f32>(ddgiParam(13u)), bitcast<f32>(ddgiParam(14u)));
}

// Ray r of the frame: the spiral's point r of n, turned by the frame's rotation.
fn ddgiRayDirection(rotation: mat3x3<f32>, r: u32) -> vec3<f32> {
    return normalize(rotation * ddgiFibonacci(f32(r), f32(ddgiRayCount())));
}

// ---------------------------------------------------------------------------
// §4.2: n rays from each probe's centre; each hit kept as a surfel, its position
// and distance, its normal and object (-1 for a miss, which keeps its direction instead). One texel per ray: rays
// across, probes down.

@group(3) @binding(1) var gSurfelPositionOut: texture_storage_2d<rgba32float, write>;
@group(3) @binding(2) var gSurfelNormalOut: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8, 1)
fn ddgiTraceCS(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= ddgiRayCount() || id.y >= ddgiProbeCount()) {
        return;
    }
    let origin = ddgiProbePosition(id.y);
    let dir = ddgiRayDirection(ddgiRotation(), id.x);
    let hit = traceScene(origin, dir, 100.0, NO_HIT);
    let q = vec2<i32>(id.xy);
    if (hit.object == NO_HIT) {
        textureStore(gSurfelPositionOut, q, vec4<f32>(origin, -1.0));
        textureStore(gSurfelNormalOut, q, vec4<f32>(dir, -1.0));
        return;
    }
    // The normal on the side the ray came from.
    let n = select(hit.normal, -hit.normal, dot(hit.normal, dir) > 0.0);
    textureStore(gSurfelPositionOut, q, vec4<f32>(origin + dir * hit.t, hit.t));
    textureStore(gSurfelNormalOut, q, vec4<f32>(n, f32(hit.object)));
}

// ---------------------------------------------------------------------------
// §4.3: each surfel shaded as a camera pixel is, seen from its probe: the sun,
// and the indirect light of last frame's probes (§5.3), without the glossy part
// (the room is diffuse). A miss sees the sky.

@group(3) @binding(1) var gSurfelPosition: texture_2d<f32>;
@group(3) @binding(2) var gSurfelNormal: texture_2d<f32>;
@group(3) @binding(3) var gShadeIrradiance: texture_2d<f32>;
@group(3) @binding(4) var gShadeDistance: texture_2d<f32>;
@group(3) @binding(5) var gSurfelRadianceOut: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8, 1)
fn ddgiShadeCS(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= ddgiRayCount() || id.y >= ddgiProbeCount()) {
        return;
    }
    let q = vec2<i32>(id.xy);
    let s = textureLoad(gSurfelPosition, q, 0);
    let m = textureLoad(gSurfelNormal, q, 0);
    let dir = ddgiRayDirection(ddgiRotation(), id.x);
    if (m.w < 0.0) {
        textureStore(gSurfelRadianceOut, q, vec4<f32>(environmentRadiance(dir), 0.0));
        return;
    }
    let object = u32(m.w);
    let o = gObjects[object];
    var e = ddgiSun(s.xyz, m.xyz, object, ddgiPassSun());
    if (gShading.multiBounce > 0.5) {
        e += ddgiQuery(gShadeIrradiance, gShadeDistance, s.xyz, m.xyz, -dir).irradiance;
    }
    let radiance = o.albedoRoughness.rgb / PI * e + o.emissive.rgb * o.emissive.w;
    textureStore(gSurfelRadianceOut, q, vec4<f32>(radiance, 1.0));
}

// ---------------------------------------------------------------------------
// §4.4, Eq. 1: each interior texel of a probe's map blends in its rays, each
// weighted by the cosine between the ray and the texel's direction; the lab
// divides the weighted sum by the weights' sum, so a texel holds a mean, and
// blends it with the old value at the rate 1 - α (p10). Word 2 is 1 on a frame
// that starts from nothing (α = 0 then: the lab's start).

@group(3) @binding(1) var gUpdateSurfelPosition: texture_2d<f32>;
@group(3) @binding(2) var gUpdateSurfelRadiance: texture_2d<f32>;
@group(3) @binding(3) var gUpdateOld: texture_2d<f32>;
@group(3) @binding(4) var gUpdateOut: texture_storage_2d<rgba16float, write>;

fn ddgiHysteresis() -> f32 {
    return select(gShading.hysteresis, 0.0, ddgiParam(2u) != 0u);
}

@compute @workgroup_size(8, 8, 1)
fn ddgiUpdateIrradianceCS(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = vec2<i32>(id.xy);
    let place = ddgiAtlasPlace(q, DDGI_IRRADIANCE_SIDE);
    if (place.probe >= ddgiProbeCount() || any(place.t < vec2<i32>(0)) || any(place.t >= vec2<i32>(DDGI_IRRADIANCE_SIDE))) {
        return;
    }
    let texel = ddgiTexelDirection(place.t, DDGI_IRRADIANCE_SIDE);
    let rotation = ddgiRotation();
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var r = 0u; r < ddgiRayCount(); r++) {
        let w = max(0.0, dot(texel, ddgiRayDirection(rotation, r)));
        if (w >= 1e-6) {
            sum += w * textureLoad(gUpdateSurfelRadiance, vec2<i32>(i32(r), i32(place.probe)), 0).rgb;
            weights += w;
        }
    }
    let old = textureLoad(gUpdateOld, q, 0);
    var value = old.rgb;
    // The α the texel was blended with, kept in its fourth channel for the demonstrations: 1 when no ray counted.
    var alpha = 1.0;
    if (weights > 1e-6) {
        alpha = ddgiHysteresis();
        value = mix(sum / weights, old.rgb, alpha);
    }
    textureStore(gUpdateOut, q, vec4<f32>(value, alpha));
}

// The distances: the same rays, weighted by a cosine-power lobe (§4.4 Technical Notes), each ray's distance to
// its surfel and its square; a miss, or a hit farther than the longest distance kept, counts as that distance.
// Rays weighted below 0.001 are left out (p11).
@compute @workgroup_size(8, 8, 1)
fn ddgiUpdateDistanceCS(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = vec2<i32>(id.xy);
    let place = ddgiAtlasPlace(q, DDGI_DISTANCE_SIDE);
    if (place.probe >= ddgiProbeCount() || any(place.t < vec2<i32>(0)) || any(place.t >= vec2<i32>(DDGI_DISTANCE_SIDE))) {
        return;
    }
    let texel = ddgiTexelDirection(place.t, DDGI_DISTANCE_SIDE);
    let far = ddgiMaxDistance();
    let rotation = ddgiRotation();
    var sum = vec2<f32>(0.0);
    var weights = 0.0;
    for (var r = 0u; r < ddgiRayCount(); r++) {
        let w = pow(max(0.0, dot(texel, ddgiRayDirection(rotation, r))), gShading.depthSharpness);
        if (w >= 0.001) {
            let s = textureLoad(gUpdateSurfelPosition, vec2<i32>(i32(r), i32(place.probe)), 0);
            let d = select(min(s.w, far), far, s.w < 0.0);
            sum += w * vec2<f32>(d, d * d);
            weights += w;
        }
    }
    let old = textureLoad(gUpdateOld, q, 0);
    var value = old.xy;
    if (weights > 1e-6) {
        value = mix(sum / weights, old.xy, ddgiHysteresis());
    }
    textureStore(gUpdateOut, q, vec4<f32>(value, 0.0, 1.0));
}

// ---------------------------------------------------------------------------
// Fig. 3: each tile's interior copied into the atlas the frame reads, and its
// gutter filled from the texels the octahedron continues into
// (ddgi_shading.wgsl `ddgiGutterSource`). Word 2 is the map's interior side.

@group(3) @binding(1) var gGutterIn: texture_2d<f32>;
@group(3) @binding(2) var gGutterOut: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn ddgiGuttersCS(@builtin(global_invocation_id) id: vec3<u32>) {
    let side = i32(ddgiParam(2u));
    let q = vec2<i32>(id.xy);
    let place = ddgiAtlasPlace(q, side);
    if (place.probe >= ddgiProbeCount()) {
        return;
    }
    let source = ddgiAtlasTexel(place.probe, ddgiGutterSource(place.t, side), side);
    textureStore(gGutterOut, q, textureLoad(gGutterIn, source, 0));
}

// ---------------------------------------------------------------------------
// The query at points the plan names (gpu.rs `PICK_POINTS`): each point's
// position, normal, and direction to its viewer in; its irradiance and its cage's
// eight probes out, with each probe's weights (ddgiQuery). Word 2 is the count.

@group(3) @binding(1) var gPickIrradiance: texture_2d<f32>;
@group(3) @binding(2) var gPickDistance: texture_2d<f32>;
@group(3) @binding(3) var<storage, read> gPickPoints: array<vec4<f32>>;
@group(3) @binding(4) var<storage, read_write> gPickOut: array<vec4<f32>>;

// Vectors per point in gPickOut: the irradiance, then two per cage probe.
const DDGI_PICK_STRIDE: u32 = 17u;

@compute @workgroup_size(64, 1, 1)
fn ddgiPickCS(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= ddgiParam(2u)) {
        return;
    }
    let X = gPickPoints[3u * id.x].xyz;
    let n = normalize(gPickPoints[3u * id.x + 1u].xyz);
    let wo = normalize(gPickPoints[3u * id.x + 2u].xyz);
    let q = ddgiQuery(gPickIrradiance, gPickDistance, X, n, wo);
    let base = DDGI_PICK_STRIDE * id.x;
    gPickOut[base] = vec4<f32>(q.irradiance, 1.0);
    for (var i = 0u; i < 8u; i++) {
        let c = q.probes[i];
        gPickOut[base + 1u + 2u * i] = vec4<f32>(f32(c.probe), c.backface, c.visibility, c.weight);
        gPickOut[base + 2u + 2u * i] = vec4<f32>(c.irradiance, c.trilinear);
    }
}

// ---------------------------------------------------------------------------
// The lab's path-traced reference (the paper compares against path tracing,
// §6): per pixel, one path a frame from the camera, the sun sampled at every
// vertex with a shadow ray, cosine-sampled bounces, the sky on a miss; averaged
// into the reference images (one channel each) while nothing changes. Words 0 and 1 are the viewport's size,
// 2 the frames already averaged, 3 the frame's seed. The camera's ray skips the
// objects cut away from it (gFrame.counts.w), as the raster does.

@group(3) @binding(1) var gReferenceR: texture_storage_2d<r32float, read_write>;
@group(3) @binding(2) var gReferenceG: texture_storage_2d<r32float, read_write>;
@group(3) @binding(3) var gReferenceB: texture_storage_2d<r32float, read_write>;

// The most bounces a path takes after the camera's hit.
const DDGI_REFERENCE_BOUNCES: u32 = 4u;

fn ddgiHash(x: u32) -> u32 {
    // PCG's output permutation of one LCG step.
    let s = x * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn ddgiRandom(state: ptr<function, u32>) -> f32 {
    *state = ddgiHash(*state);
    return f32(*state >> 8u) / 16777216.0;
}

// The camera's nearest hit, skipping the objects hidden from it.
fn ddgiCameraHit(ro: vec3<f32>, rd: vec3<f32>) -> SceneHit {
    var hit = SceneHit(1000.0, NO_HIT, vec3<f32>(0.0, 1.0, 0.0));
    for (var i = 0u; i < gFrame.counts.x; i++) {
        if (i < 32u && (gFrame.counts.w & (1u << i)) != 0u) {
            continue;
        }
        let h = intersectObject(gObjects[i], ro, rd, hit.t);
        if (h.hit) {
            hit = SceneHit(h.t, i, h.normal);
        }
    }
    return hit;
}

// A direction about n, distributed as cos θ / π.
fn ddgiCosineSample(n: vec3<f32>, u: vec2<f32>) -> vec3<f32> {
    let r = sqrt(u.x);
    let phi = 2.0 * PI * u.y;
    let local = vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(0.0, 1.0 - u.x)));
    return normalize(tangentBasis(n) * local);
}

// The light arriving at a point from direction d: the path's sun and sky, bounce after bounce. A bounce may hit
// the object it leaves (the teapot's spout and body, a wall across the room): only the start's offset off the
// surface keeps it from its own point. The sun's shadow rays skip their own object, as the scene pass's do
// (`ddgiSun`, the lab's `shadowVisibility`).
fn ddgiIncoming(start: vec3<f32>, d0: vec3<f32>, state: ptr<function, u32>) -> vec3<f32> {
    var ro = start;
    var d = d0;
    var throughput = vec3<f32>(1.0);
    var sum = vec3<f32>(0.0);
    for (var b = 0u; b < DDGI_REFERENCE_BOUNCES; b++) {
        let hit = traceScene(ro, d, 100.0, NO_HIT);
        if (hit.object == NO_HIT) {
            sum += throughput * environmentRadiance(d);
            break;
        }
        // At the hit: its albedo over π times the sun there, and the next bounce weighted by its albedo.
        let x = ro + d * hit.t;
        let n = select(hit.normal, -hit.normal, dot(hit.normal, d) > 0.0);
        let albedo = gObjects[hit.object].albedoRoughness.rgb;
        sum += throughput * albedo / PI * ddgiSun(x, n, hit.object, ddgiSunDirection());
        throughput *= albedo;
        ro = x + n * 1e-3;
        d = ddgiCosineSample(n, vec2<f32>(ddgiRandom(state), ddgiRandom(state)));
    }
    return sum;
}

@compute @workgroup_size(8, 8, 1)
fn ddgiReferenceCS(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<u32>(ddgiParam(0u), ddgiParam(1u));
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let q = vec2<i32>(id.xy);
    var state = ddgiHash(id.x + size.x * id.y + ddgiHash(ddgiParam(3u)));
    let uv = (vec2<f32>(id.xy) + vec2<f32>(ddgiRandom(&state), ddgiRandom(&state))) / vec2<f32>(size);
    let eye = gFrame.camera.position;
    let rd = viewRay(uv);
    let hit = ddgiCameraHit(eye, rd);
    var color = skyRadiance(rd);
    if (hit.object != NO_HIT) {
        // The camera's hit: its sun, and its indirect irradiance as π times one cosine-sampled path's light.
        let x = eye + rd * hit.t;
        let n = select(hit.normal, -hit.normal, dot(hit.normal, rd) > 0.0);
        let albedo = gObjects[hit.object].albedoRoughness.rgb;
        let d = ddgiCosineSample(n, vec2<f32>(ddgiRandom(&state), ddgiRandom(&state)));
        let indirect = PI * ddgiIncoming(x + n * 1e-3, d, &state);
        let direct = ddgiSun(x, n, hit.object, ddgiSunDirection());
        color = albedo / PI * (direct * gShading.direct + indirect * gShading.indirect);
    }
    // The running mean: frame n of the average weighs 1 / (n + 1).
    let k = 1.0 / (f32(ddgiParam(2u)) + 1.0);
    textureStore(gReferenceR, q, vec4<f32>(mix(textureLoad(gReferenceR, q).x, color.r, k), 0.0, 0.0, 0.0));
    textureStore(gReferenceG, q, vec4<f32>(mix(textureLoad(gReferenceG, q).x, color.g, k), 0.0, 0.0, 0.0));
    textureStore(gReferenceB, q, vec4<f32>(mix(textureLoad(gReferenceB, q).x, color.b, k), 0.0, 0.0, 0.0));
}
