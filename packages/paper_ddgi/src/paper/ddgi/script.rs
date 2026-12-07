//! What the investigation's scripts (script/*.lam, lab/src/script/runtime.rs) read from its code: the worked
//! example of the Chebyshev test (script/chebyshev.lam), so no number on its canvas is typed in or computed apart
//! from the functions the passes mirror (cpu.rs).
//!
//! | Native | Returns |
//! |---|---|
//! | `chebyshevSamples` | the example texel's ray distances: seeded, three quarters near a wall 2.1 m away, a quarter near an edge 0.9 m away |
//! | `chebyshevMoments` | their mean and mean square, the two moments a distance texel keeps (§4.4) |
//! | `chebyshevShare t` | the share of them that reach at least `t` |
//! | `chebyshevBound t` | Chebyshev's one-tailed bound on that share (1 up to the mean; `cpu::chebyshev_bound`) |
//! | `chebyshevCubed t` | the bound cubed, as the reference code weights a probe (`cpu::chebyshev`) |

use super::cpu;
use lab::script::lamlet::embed::{Error, NativeRegistry};
use lab::utility::selftest::Rng;
use std::sync::OnceLock;

/// The example's rays: how many reach the wall and the edge, and each group's distance and spread (metres).
const WALL: (usize, f32, f32) = (90, 2.1, 0.12);
const EDGE: (usize, f32, f32) = (30, 0.9, 0.08);

lab::lamlet_record! {
    /// The two moments of the example's distances.
    pub struct ChebyshevMoments {
        pub mean: f64 = "mean",
        pub mean_square: f64 = "meanSquare",
    }
}

/// The example's distances, drawn once from its seed: each group's around its distance (a normal spread, by the
/// Box-Muller transform), kept inside the plot's 0 to 3 m.
fn samples() -> &'static [f32] {
    static SAMPLES: OnceLock<Vec<f32>> = OnceLock::new();
    SAMPLES.get_or_init(|| {
        let mut rng = Rng(0x00c4_eb15_4e7d);
        let mut out = Vec::new();
        for (count, at, spread) in [EDGE, WALL] {
            for _ in 0..count {
                let (u, v) = (1.0 - rng.next(), rng.next());
                let z = (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos();
                out.push((at + spread * z).clamp(0.0, 3.0));
            }
        }
        out
    })
}

/// The example's mean and mean square.
fn moments() -> (f32, f32) {
    let s = samples();
    let n = s.len() as f32;
    (
        s.iter().sum::<f32>() / n,
        s.iter().map(|d| d * d).sum::<f32>() / n,
    )
}

pub fn register(natives: &mut NativeRegistry) -> Result<(), Error> {
    natives
        .function("paper_ddgi/chebyshev-samples", |_, ()| {
            Ok(samples().iter().map(|&d| f64::from(d)).collect::<Vec<_>>())
        })
        .doc("Fn([], List(Float)). The example texel's ray distances: seeded, three quarters near a wall 2.1 m away, a quarter near an edge 0.9 m away.")
        .register()?;
    natives
        .function("paper_ddgi/chebyshev-moments", |_, ()| {
            let (mean, mean_square) = moments();
            Ok(ChebyshevMoments {
                mean: f64::from(mean),
                mean_square: f64::from(mean_square),
            })
        })
        .doc("Fn([], {mean: Float, meanSquare: Float}). The example's mean and mean square, the moments a distance texel keeps.")
        .register()?;
    natives
        .function("paper_ddgi/chebyshev-share", |_, (t,): (f64,)| {
            let s = samples();
            let reach = s.iter().filter(|&&d| f64::from(d) >= t).count();
            Ok(reach as f64 / s.len() as f64)
        })
        .doc("Fn([Float], Float). The share of the example's distances that reach at least t.")
        .register()?;
    natives
        .function("paper_ddgi/chebyshev-bound", |_, (t,): (f64,)| {
            let (mean, mean_square) = moments();
            Ok(f64::from(cpu::chebyshev_bound(mean, mean_square, t as f32)))
        })
        .doc("Fn([Float], Float). Chebyshev's one-tailed bound on the share that reaches at least t: 1 up to the mean.")
        .register()?;
    natives
        .function("paper_ddgi/chebyshev-cubed", |_, (t,): (f64,)| {
            let (mean, mean_square) = moments();
            Ok(f64::from(cpu::chebyshev(mean, mean_square, t as f32)))
        })
        .doc("Fn([Float], Float). The bound cubed, as the reference code weights a probe.")
        .register()?;
    Ok(())
}
