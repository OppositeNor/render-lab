//! The `graph --json` report, shared by the command and the RPC `graph` method: the frame's graph, the problems
//! it found (the graph's own, the WGSL lint's, the source index's), and the engine passes the source index maps.

use crate::graph::{FrameGraph, lint};
use crate::investigation::{self, Investigation};
use crate::sources::SourceIndex;
use anyhow::Result;
use serde_json::{Value, json};

/// One investigation's frame graph and what is wrong with it.
pub struct Report {
    pub graph: FrameGraph,
    pub problems: Vec<String>,
    /// The engine passes the source index maps to the graph's nodes.
    pub index: &'static SourceIndex,
}

impl Report {
    /// The graph of `investigation`'s frame, checked against the WGSL and the source index.
    pub fn of(investigation: &'static dyn Investigation) -> Result<Report> {
        investigation::scoped(investigation, || {
            let shading = investigation.scene_shading();
            let graph = FrameGraph::new(shading, &[]);
            let mut problems = graph.errors.clone();
            if let Some(shading) = shading {
                problems.extend(lint(shading)?);
            }
            let index = crate::sources::index();
            for pass in &index.passes {
                if graph.node(&pass.lab).is_none() {
                    problems.push(format!(
                        "source index: pass `{}` maps `{}`, which is no node of the graph",
                        pass.engine, pass.lab
                    ));
                }
                for key in pass
                    .sources
                    .iter()
                    .filter(|key| !index.entries.contains_key(*key))
                {
                    problems.push(format!(
                        "source index: pass `{}` cites `{key}`, which is no entry",
                        pass.engine
                    ));
                }
            }
            Ok(Report {
                graph,
                problems,
                index,
            })
        })
    }

    /// The report as `graph --json` prints it: the graph, its problems, and the engine passes.
    pub fn json(&self) -> Value {
        let mut value = self.graph.json();
        value["errors"] = json!(self.problems);
        value["engine"] = json!(
            self.index
                .passes
                .iter()
                .map(|pass| json!({"node": pass.lab, "pass": pass.engine, "sources": pass.sources}))
                .collect::<Vec<_>>()
        );
        value
    }
}
