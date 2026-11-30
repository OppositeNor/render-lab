//! Chapter 8's numbers, the scripts, the clicks, the timeline's beats, and the story's listings and action.

use super::*;

/// The scripts (script/logic.lam): marchCone's steps on the story's frames, and pickSliceCell's cell.
pub(super) fn check_scripts(
    report: &mut Report,
    renderer: &mut lab::renderer::Renderer,
) -> Result<()> {
    let w = world::world();
    // The scripts (script/logic.lam): marchCone steps the cone one sample every `seconds` on every frame the
    // story runs it, and pickSliceCell picks the leaf under a click at the slice's height.
    let timeline = lab::shot::Timeline::load(
        &lab::resources::root()
            .join("packages/godot_voxelgi_narration/build/timelines/en/timeline.json"),
    )?;
    let (mut checked, mut differ) = (0, Vec::new());
    for key in timeline
        .keys
        .iter()
        .filter(|k| k.run.as_ref().is_some_and(|r| r.name == "marchCone"))
    {
        for f in key.frame..(key.frame + 600).min(timeline.total_frames) {
            // Each frame the action runs: the step the script set, against the step its seconds and start imply.
            let st = timeline.state_at(f);
            let Some(a) = st.actions.iter().find(|a| a.key == "marchCone") else {
                continue;
            };
            let seconds: f32 = a.arg("seconds").map_err(anyhow::Error::msg)?;
            let from: Option<u32> = a.arg("from").map_err(anyhow::Error::msg)?;
            let to: Option<u32> = a.arg("to").map_err(anyhow::Error::msg)?;
            let rust =
                (from.unwrap_or(0) + (a.elapsed / seconds) as u32).min(to.unwrap_or(16)) as f32;
            checked += 1;
            if st.p("coneSteps") != rust {
                differ.push(json!({"frame": f, "script": st.p("coneSteps"), "rust": rust}));
            }
        }
    }
    let shown0 = shot::for_demo(Demo::Room);
    let content =
        lab::shader_data::build_frame(&shown0, &renderer.statics, [640.0, 360.0], 1.0, 0.0);
    let s = w.probe.octree_size;
    let mut clicks = 0;
    for height in [0.0f32, 0.3, 1.27, 2.9] {
        // At four slice heights and 41 x 41 points, the script's pick against the Rust one.
        let mut shown = shot::for_demo(Demo::Room);
        shown.set("sliceHeight", height);
        for i in 0..=40 {
            for j in 0..=40 {
                let uv = glam::Vec2::new(i as f32 / 40.0, j as f32 / 40.0);
                let mut state = shown.clone();
                let mut frame = lab::actions::ClickFrame {
                    shown: &shown,
                    state: &mut state,
                    uv,
                    content: &content,
                    statics: &renderer.statics,
                };
                let ran = lab::script::runtime::click("pickSliceCell", &mut frame);
                let y = super::super::demos::leaf_of(&w.probe, glam::Vec3::new(0.0, height, 0.0))
                    .y
                    .clamp(0, s.y - 1);
                let x = ((uv.x * s.x as f32) as i32).clamp(0, s.x - 1);
                let z = ((uv.y * s.z as f32) as i32).clamp(0, s.z - 1);
                clicks += 1;
                if ran != Some(true)
                    || state.p("cellX") != x as f32
                    || state.p("cellY") != y as f32
                    || state.p("cellZ") != z as f32
                {
                    differ.push(json!({"uv": [uv.x, uv.y], "height": height, "script": [state.p("cellX"), state.p("cellY"), state.p("cellZ")], "rust": [x, y, z]}));
                }
            }
        }
    }
    report.check("the scripts: marchCone steps one sample every `seconds` on the story's frames; pickSliceCell picks the leaf under the click (41 x 41 points at 4 heights)", differ.is_empty() && checked > 0, json!({"actionFrames": checked, "clicks": clicks, "differ": differ.iter().take(20).collect::<Vec<_>>()}));
    Ok(())
}

/// The click on the scene (script/logic.lam `scene`): the leaf behind the surface hit, at 41 x 41 points.
pub(super) fn check_scene_click(report: &mut Report, renderer: &mut lab::renderer::Renderer) {
    let w = world::world();
    let shown0 = shot::for_demo(Demo::Room);
    let content =
        lab::shader_data::build_frame(&shown0, &renderer.statics, [640.0, 360.0], 1.0, 0.0);
    // The click on the scene (script/logic.lam `scene`): the leaf just behind the surface the ray hits, as the
    // Rust click picked it, at 41 x 41 points of the room's view.
    let mut differ = Vec::new();
    let (mut hits, mut misses) = (0, 0);
    let projector = lab::camera::Projector::new(&content.uniforms.camera);
    let viewport = glam::Vec2::from(content.uniforms.camera.viewport_size);
    for i in 0..=40 {
        for j in 0..=40 {
            // Each point clicked: the script's cell against the Rust click's.
            let uv = glam::Vec2::new(i as f32 / 40.0, j as f32 / 40.0);
            let mut state = shown0.clone();
            let mut frame = lab::actions::ClickFrame {
                shown: &shown0,
                state: &mut state,
                uv,
                content: &content,
                statics: &renderer.statics,
            };
            let ran = lab::script::runtime::click("scene", &mut frame);
            let (ro, rd) = projector.ray(uv * viewport);
            let hit = lab::scene::trace_scene(&content.objects, ro, rd, 100.0, u32::MAX);
            let expected = hit.is_hit().then(|| {
                super::super::demos::leaf_of(&w.probe, ro + rd * hit.t - hit.normal * 0.01)
            });
            let got = [state.p("cellX"), state.p("cellY"), state.p("cellZ")];
            let same = match expected {
                Some(c) => ran == Some(true) && got == [c.x as f32, c.y as f32, c.z as f32],
                None => {
                    ran == Some(false)
                        && got == [shown0.p("cellX"), shown0.p("cellY"), shown0.p("cellZ")]
                }
            };
            if expected.is_some() {
                hits += 1
            } else {
                misses += 1
            }
            if !same {
                differ.push(json!({"uv": [uv.x, uv.y], "script": got, "rust": expected.map(|c| [c.x, c.y, c.z])}));
            }
        }
    }
    report.check("the scene click (script/logic.lam `scene`) picks the leaf behind the surface hit, as the Rust click did (41 x 41 points)", differ.is_empty() && hits > 0, json!({"hits": hits, "misses": misses, "differ": differ.iter().take(20).collect::<Vec<_>>()}));
}

/// A click on a floor cell's projected centre picks that cell's column.
pub(super) fn check_floor_click(report: &mut Report) -> Result<()> {
    let w = world::world();
    let probe = &w.probe;
    // A click on a floor cell's projected centre picks that cell's column.
    let state = shot::for_demo(Demo::Room);
    let camera = state.camera.camera_data([640.0, 360.0]);
    let projector = lab::camera::Projector::new(&camera);
    let target = Vec3::new(0.4, 0.0, 1.2);
    let cell = super::super::demos::leaf_of(probe, target - Vec3::Y * 0.01);
    let center = super::super::demos::cell_center(probe, probe.leaf_level(), cell)
        * Vec3::new(1.0, 0.0, 1.0);
    // The click is the script's (script/logic.lam `scene`), which traces from the frame's camera.
    let content = lab::frame::FrameContent::new(
        lab::scene::Scene::study_room().records(),
        lab::layout::FrameUniforms {
            camera,
            ..Default::default()
        },
    );
    let statics = lab::frame::Statics::prepare(lab::scene::SceneId::STUDY_ROOM)?;
    let mut picked = state.clone();
    let hit = projector.project(center).and_then(|(px, _)| {
        let mut frame = lab::actions::ClickFrame {
            shown: &state,
            state: &mut picked,
            uv: px / glam::Vec2::new(640.0, 360.0),
            content: &content,
            statics: &statics,
        };
        lab::script::runtime::click("scene", &mut frame)
    });
    let got = IVec3::new(
        picked.p("cellX") as i32,
        picked.p("cellY") as i32,
        picked.p("cellZ") as i32,
    );
    report.check(
        "a click on a floor cell's centre picks that cell",
        hit == Some(true) && got == cell,
        json!({"cell": cell.to_array(), "picked": got.to_array()}),
    );
    let _ = Vec2::ZERO;
    Ok(())
}

/// Every scene beat of a timeline, rendered at its middle: text, labels, listings, readouts.
pub(super) fn check_beats(
    report: &mut Report,
    renderer: &mut lab::renderer::Renderer,
    options: &lab::investigation::SelftestOptions,
) -> Result<()> {
    // Every scene beat of a timeline, rendered at its middle: text, labels, listings, readouts.
    if let Some(path) = &options.timeline {
        let timeline = lab::shot::Timeline::load(path)?;
        let mut problems = Vec::new();
        let mut beats = 0;
        for beat in timeline
            .beats
            .iter()
            .filter(|b| b.kind == lab::shot::SceneType::ThreeD)
        {
            let frame = beat.start_frame + beat.frames / 2;
            let state = timeline.state_at(frame);
            let mut req = request(&state, &timeline);
            req.chrome = lab::ui::Chrome::Recording {
                timeline: &timeline,
                frame,
            };
            req.chapter_number = beat.chapter;
            let mut r = renderer.render_frame(req, None).report;
            // A listing fits in the block style too.
            if state.panel == lab::shot::PanelMode::Code {
                let mut req = request(&state, &timeline);
                req.chrome = lab::ui::Chrome::Recording {
                    timeline: &timeline,
                    frame,
                };
                req.chapter_number = beat.chapter;
                r.code_overflow +=
                    lab::pseudocode::with_style(lab::pseudocode::Style::Blocks, || {
                        renderer.render_frame(req, None).report.code_overflow
                    });
            }
            beats += 1;
            if r.min_text_pt < lab::ui::MIN_TEXT_PT
                || r.label_overlaps > 0
                || r.labels_outside > 0
                || r.code_overflow > 0
                || r.readout_overflow > 0
                || r.formula_scale.is_some_and(|s| s < 1.0)
            {
                problems.push(json!({"beat": beat.id, "frame": frame, "minTextPt": r.min_text_pt, "labelOverlaps": r.label_overlaps, "labelsOutside": r.labels_outside, "codeOverflow": r.code_overflow, "readoutOverflow": r.readout_overflow}));
            }
        }
        report.check("every scene beat of the timeline: text >= 24 px, labels inside and apart, listings and readouts fit", problems.is_empty() && beats > 0, json!({"timeline": path, "sceneBeats": beats, "problems": problems}));
    }
    Ok(())
}

/// The listings, the demonstrations' files, the story's action, and the worked elements' places.
pub(super) fn check_story(report: &mut Report) -> Result<()> {
    let w = world::world();
    let probe = &w.probe;
    let leaves = probe.level_range(probe.leaf_level());
    let lit = world::lit_for(&LightSettings::default());
    // Listings: each cites a source entry and a demonstration, and every demonstration has one.
    {
        let index = super::super::sources::INDEX.get();
        let listings = super::super::pseudocode::all();
        let bad: Vec<&str> = listings
            .iter()
            .filter(|l| {
                !index.entries.contains_key(&l.source)
                    || l.demo
                        .as_deref()
                        .is_none_or(|d| Demo::ALL.iter().all(|x| x.key() != d))
            })
            .map(|l| l.name)
            .collect();
        let without: Vec<&str> = Demo::ALL
            .iter()
            .filter(|d| shot::demos().spec(d.id()).listing.is_none())
            .map(|d| d.key())
            .collect();
        report.check("every listing cites a source entry and a demonstration; every demonstration has a listing", bad.is_empty() && without.is_empty(), json!({"listings": listings.len(), "bad": bad, "demosWithout": without}));
    }

    let states_ok = Demo::ALL.iter().all(|&d| shot::for_demo(d).demo == d.id());
    report.check(
        "every demonstration's file loads",
        states_ok,
        json!(Demo::ALL.iter().map(|d| d.key()).collect::<Vec<_>>()),
    );

    // The story's action (actions.rs): marchCone, started at frame 30, one step every 0.5 s (15 frames).
    {
        let mut timeline = still_timeline(64, 64);
        (
            timeline.total_frames,
            timeline.beats[0].frames,
            timeline.chapters[0].end_frame,
        ) = (400, 400, 400);
        timeline.keys = serde_json::from_value(
            json!([{"frame": 0, "demo": "pixel"}, {"frame": 30, "run": {"name": "marchCone", "args": {"seconds": 0.5, "to": 6}}}, {"frame": 300, "stop": ["marchCone"]}]),
        )?;
        let valid = timeline.validate().map_err(|e| e.to_string());
        let frames = [20u64, 30, 44, 45, 60, 200, 300];
        let steps: Vec<f32> = frames
            .iter()
            .map(|&f| timeline.state_at(f).p("coneSteps"))
            .collect();
        let expected = [16.0, 0.0, 0.0, 1.0, 2.0, 6.0, 16.0];
        report.check("the marchCone action steps coneSteps through a timeline up to its end, and stopping it hands coneSteps back", valid.is_ok() && steps == expected, json!({"valid": valid, "frames": frames, "steps": steps, "expected": expected}));
    }

    // The worked elements' places (for the story's cameras).
    {
        let (leaf_box, leaf) = super::super::demos::worked_leaf(w);
        let light_cell = demos_leaf(super::super::demos::LIGHT_POINT).map(|c| {
            super::super::demos::cell_center(probe, probe.leaf_level(), probe.data[c].pos())
                .to_array()
        });
        let bounce_cell = demos_leaf(super::super::demos::BOUNCE_POINT).map(|c| {
            super::super::demos::cell_center(probe, probe.leaf_level(), probe.data[c].pos())
                .to_array()
        });
        let rejected: Vec<[f32; 4]> = super::super::demos::descent(w)
            .iter()
            .filter(|d| !d.overlaps)
            .map(|d| (d.aabb.center() + NODE).extend(d.level as f32).to_array())
            .collect();
        let max_light = lit.outputs[leaves.clone()]
            .iter()
            .map(|v| v.max_element())
            .fold(0.0f32, f32::max);
        report.check("the worked elements (information)", true, json!({"bakePoint": super::super::demos::bake_point(&w.scene).to_array(), "leafCentre": (leaf_box.center() + NODE).to_array(), "leaf": leaf.to_array(), "rejectedChildren": rejected, "lightCell": light_cell, "bounceCell": bounce_cell, "brightestLeafLight": max_light}));
    }
    Ok(())
}

/// The numbers chapter 8 says (cost.rs, update.rs).
pub(super) fn check_cost_numbers(report: &mut Report) {
    // The numbers chapter 8 says (cost.rs, update.rs).
    let state = shot::for_demo(Demo::Cost);
    let c = super::super::cost::costs(&state);
    let mut one = state.clone();
    one.set("giTwoBounces", 0.0);
    let one_bounce = super::super::update::update_dispatches(&one).0;
    let ok = c.leaves == 42_289
        && c.texels == 1_048_576
        && c.dispatches == 32
        && one_bounce == 16
        && c.low_steps == 7
        && c.spec_steps[0] == 2
        && c.spec_steps[2] == 381
        && c.passes == 2;
    report.check(
        "chapter 8's numbers: 42,289 leaves against 1,048,576 texels of mip 0; 32 dispatches an update with two bounces (16 with one); a Low cone at most 7 steps; the reflection cone 2 steps at roughness 1, 381 at 0",
        ok,
        json!({"leaves": c.leaves, "texels": c.texels, "dispatches": c.dispatches, "oneBounce": one_bounce, "workgroups": c.workgroups, "lowSteps": c.low_steps, "highSteps": c.high_steps, "specSteps": c.spec_steps}),
    );
}
