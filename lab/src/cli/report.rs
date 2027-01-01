//! The commands that check and list: what an investigation and its packages hold, printed as text or JSON.

use super::*;
use serde_json::json;

/// Runs a command that checks or lists for the investigation `chosen`.
pub(super) fn report(command: Command, chosen: &'static dyn Investigation) -> Result<()> {
    match command {
        Command::I18n { check } => {
            let report = crate::i18n::report();
            println!("{}", serde_json::to_string_pretty(&report)?);
            if check && report.iter().any(|r| r["problems"].as_u64() != Some(0)) {
                bail!("a text table has a missing key or a character without a glyph");
            }
            Ok(())
        }
        Command::Formulas { check } => {
            let report = crate::formula::check_files(&check)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report.iter().any(|r| r["error"] != serde_json::Value::Null) {
                bail!("a formula failed its check");
            }
            Ok(())
        }
        Command::Knowledge {
            known,
            levels,
            json,
        } => knowledge(chosen, &known, levels, json),
        Command::Graph { dot, json } => graph(chosen, dot.as_deref(), json),
        Command::PassSource { node, json } => pass_source(chosen, &node, json),
        Command::Performance { demo, json } => performance(chosen, demo.as_deref(), json),
        Command::Values { json, label, scope } => values(json, label, scope),
        Command::Story(StoryCommand::Keys) => {
            let keys =
                crate::script::keys::keys(investigation::current()).map_err(anyhow::Error::msg)?;
            println!("{}", serde_json::to_string_pretty(&keys)?);
            Ok(())
        }
        Command::Story(StoryCommand::Headings { translation }) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::script::keys::heading_keys(translation))?
            );
            Ok(())
        }
        Command::Story(StoryCommand::Schema) => {
            let schema = crate::script::keys::schema(investigation::current())
                .map_err(anyhow::Error::msg)?;
            println!("{}", serde_json::to_string_pretty(&schema)?);
            Ok(())
        }
        Command::Story(StoryCommand::Check { file, timeline }) => story_check(&file, timeline),
        Command::Choices { json } => choices(json),
        Command::Actions { json } => actions(json),
        Command::Clips { json } => clips(json),
        Command::Images { json } => images(json),
        Command::Layout { json } => layout(json),
        _ => unreachable!("`run` runs the other commands"),
    }
}

/// `pass-source`: the WGSL a frame-graph pass is compiled from: its entry points and what they use, each piece
/// under the file and line it comes from (the full-screen DAG's source view).
fn pass_source(
    chosen: &'static dyn investigation::Investigation,
    node: &str,
    json: bool,
) -> Result<()> {
    let shading = chosen.scene_shading();
    let graph = crate::graph::FrameGraph::new(shading, &[]);
    let Some(i) = graph.node(node) else {
        bail!(
            "no frame-graph node `{node}` (nodes: {})",
            graph
                .nodes
                .iter()
                .map(|n| n.name)
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    let (module, entries) = crate::graph::source_of(shading, &graph.nodes[i]);
    let items = crate::shader_source::cached(module, &entries).map_err(anyhow::Error::msg)?;
    // Each piece under the file and line it comes from, as the source pane shows it.
    let mut source = String::new();
    for (k, item) in items.iter().enumerate() {
        if k > 0 {
            source.push('\n');
        }
        source.push_str(&format!("// {}:{}\n{}\n", item.file, item.line, item.text));
    }
    if json {
        let pieces: Vec<serde_json::Value> = items
            .iter()
            .map(|item| {
                serde_json::json!({
                    "name": &item.name,
                    "kind": item.kind,
                    "file": &item.file,
                    "line": item.line,
                    "text": &item.text,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "node": node,
                "module": module,
                "entries": entries,
                "source": source,
                "items": pieces,
            }))?
        );
    } else {
        print!("{source}");
    }
    Ok(())
}

/// `performance`: the RPC `perf` view after an offscreen open and sixty more frames.
///
/// Opening settles sixteen frames with timing already on, then `step(60)` draws sixty more. The answer is
/// `performance_json`: per-pass `meanMs`/`p95Ms` cover up to the latest 30 measured frames, `lastMs` is the last
/// measured frame, `totalsMs` holds the collected frame GPU totals, and `framesMs` the recent wall-clock intervals.
fn performance(
    chosen: &'static dyn investigation::Investigation,
    demo: Option<&str>,
    json: bool,
) -> Result<()> {
    let mut runtime = crate::viewer::Runtime::default();
    let opened = runtime
        .open(chosen, demo, 1600, 900, crate::text::DEFAULT_UI_SCALE)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    runtime.step(60).map_err(|e| anyhow::anyhow!("{e}"))?;
    let app = runtime.app_mut().map_err(|e| anyhow::anyhow!("{e}"))?;
    let view = crate::viewer::query::performance(app).map_err(|e| anyhow::anyhow!("{e}"))?;
    let result = crate::viewer::query::performance_json(&view);
    runtime.shutdown();
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!("{}: {}", opened.package, opened.demo);
        println!(
            "GPU: {}; timestamps: {}",
            view.gpu,
            if view.timestamps {
                "yes"
            } else {
                "no"
            }
        );
        for (name, mean, p95, last) in &view.passes {
            println!("  {name:<32} mean {mean:.3} ms  p95 {p95:.3} ms  last {last:.3} ms");
        }
    }
    Ok(())
}

/// `values`: the keys the dock, timelines, and stories set, as text or JSON.
fn values(json: bool, label: Option<String>, scope: Option<String>) -> Result<()> {
    use crate::values::Value;
    let entries: Vec<&crate::values::Entry> = crate::values::list()
        .into_iter()
        .filter(|e| label.as_deref().is_none_or(|l| e.has_label(l)))
        .filter(|e| {
            scope
                .as_deref()
                .is_none_or(|s| e.key.starts_with(&format!("{s}.")))
        })
        .collect();
    let numbers = |v: Option<Value>| {
        v.map(|v| {
            v.components()
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        })
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&crate::values::json(&entries))?
        );
    } else {
        for e in entries {
            let channels = if e.components.is_empty() {
                String::new()
            } else {
                format!(" ({})", e.components.join(", "))
            };
            let default = numbers(e.default)
                .map(|d| format!(" = {d}"))
                .unwrap_or_default();
            let ranges: Vec<String> = (0..e.ty.components())
                .filter_map(|i| e.range_of(i))
                .map(|r| format!("{}..{}", r.0, r.1))
                .collect();
            let range = if ranges.is_empty() {
                String::new()
            } else if e.component_ranges.is_empty() {
                format!(" in {}", ranges[0])
            } else {
                format!(" in {}", ranges.join(", "))
            };
            let labels = if e.labels.is_empty() {
                String::new()
            } else {
                format!(" [{}]", e.labels.join(", "))
            };
            let choice = e
                .choices
                .map(|c| format!(" choice of {} ({})", c.name, c.names()))
                .unwrap_or_default();
            let engine = e.engine.map(|p| format!(" engine {p}")).unwrap_or_default();
            println!(
                "{}{channels}: {}{default}{range} {:?}{labels}{choice}{engine}",
                e.key,
                e.ty.name(),
                e.unit
            );
            if !e.doc.is_empty() {
                println!("    {}", e.doc);
            }
        }
    }
    Ok(())
}

/// `choices`: the choices (enums), their options, and where their WGSL constants go.
fn choices(json: bool) -> Result<()> {
    let all = investigation::current().choices();
    if json {
        let rows: Vec<_> = all
            .iter()
            .map(|c| {
                let options: Vec<_> = c.options.iter().enumerate().map(|(index, o)| {
                    json!({"index": index, "name": o.name, "text": c.option_text(index)})
                }).collect();
                let wgsl = c.wgsl.map(
                    |prefix| json!({"prefix": prefix, "package": c.package, "file": c.wgsl_file()}),
                );
                json!({"name": c.name, "options": options, "wgsl": wgsl})
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    for choices in all {
        let options: Vec<String> = (0..choices.options.len())
            .map(|i| {
                format!(
                    "{i} {} ({})",
                    choices.options[i].name,
                    choices.option_text(i)
                )
            })
            .collect();
        println!("{}: {}", choices.name, options.join(", "));
        if let Some(prefix) = choices.wgsl {
            println!(
                "    WGSL {prefix}_*, written to {}'s {}",
                choices.package,
                choices.wgsl_file()
            );
        }
    }
    Ok(())
}

/// `actions`: the click handlers and actions, the code's and the scripts'.
fn actions(json: bool) -> Result<()> {
    let actions = investigation::current().actions();
    let script_clicks = crate::script::runtime::click_handlers();
    let script_actions = crate::script::runtime::actions();
    if json {
        let mut clicks = Vec::new();
        for c in actions.clicks {
            clicks.push(json!({"key": c.key, "doc": c.doc, "script": false}));
        }
        for key in script_clicks {
            clicks.push(json!({"key": key, "script": true}));
        }
        let mut specs = Vec::new();
        let arg = |key: &str, kind: crate::actions::ArgKind, required: bool| json!({"key": key, "kind": kind.describe(), "required": required});
        for a in script_actions {
            let args: Vec<_> = a
                .args
                .iter()
                .map(|v| arg(&v.key, v.kind, v.required))
                .collect();
            specs.push(json!({"key": a.name, "args": args, "script": true}));
        }
        for a in actions.specs {
            let args: Vec<_> = a
                .args
                .iter()
                .map(|v| arg(v.key, v.kind, v.required))
                .collect();
            specs.push(json!({"key": a.key, "args": args, "doc": a.doc, "script": false}));
        }
        println!("{:#}", json!({"clicks": clicks, "actions": specs}));
        return Ok(());
    }
    for click in actions.clicks {
        println!("click {}", click.key);
        if !click.doc.is_empty() {
            println!("    {}", click.doc);
        }
    }
    for click in script_clicks {
        println!("click {click} (a script's)");
    }
    for action in script_actions {
        let args: Vec<String> = action.args.iter().map(|a| a.describe()).collect();
        println!("{}({}) (a script's)", action.name, args.join(", "));
    }
    for spec in actions.specs {
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|a| {
                format!(
                    "{}: {}{}",
                    a.key,
                    a.kind.describe(),
                    if a.required {
                        ""
                    } else {
                        " (optional)"
                    }
                )
            })
            .collect();
        println!("{}({})", spec.key, args.join(", "));
        if !spec.doc.is_empty() {
            println!("    {}", spec.doc);
        }
    }
    Ok(())
}

/// `clips`: the scripts' clips, each with its length and its tracks.
fn clips(json: bool) -> Result<()> {
    use crate::clip::Track;
    let clips = crate::script::runtime::clips();
    if json {
        let mut rows = Vec::new();
        for clip in clips {
            let tracks: Vec<_> = clip.tracks.iter().map(|track| {
                let label = track.label();
                match track {
                    Track::Keys { keys, channel } => {
                        let keys: Vec<_> = keys.iter().map(|k| json!({"at": k.at, "value": k.value})).collect();
                        json!({"kind": "keys", "label": label, "channel": channel, "keys": keys})
                    }
                    Track::Motion { at, motion } => json!({"kind": "motion", "label": label, "at": at,
                        "seconds": motion.seconds().copied().unwrap_or(0.0)}),
                    Track::Run { at, seconds, animation } => json!({"kind": "run", "label": label,
                        "animation": animation, "at": at, "seconds": seconds}),
                }
            }).collect();
            rows.push(json!({"name": clip.name, "seconds": clip.seconds(), "tracks": tracks}));
        }
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    for clip in clips {
        println!("{} ({:.2} s)", clip.name, clip.seconds());
        for track in &clip.tracks {
            let what = match track {
                Track::Keys { keys, .. } => keys
                    .iter()
                    .map(|k| format!("{:.2} s: {}", k.at, k.value))
                    .collect::<Vec<_>>()
                    .join(", "),
                Track::Motion { at, motion } => format!(
                    "a motion from {at:.2} s for {:.2} s",
                    motion.seconds().copied().unwrap_or(0.0)
                ),
                Track::Run { at, seconds, .. } if *seconds <= 0.0 => {
                    format!("from {at:.2} s for ever")
                }
                Track::Run { at, seconds, .. } => format!("from {at:.2} s for {seconds:.2} s"),
            };
            println!("    {}: {what}", track.label());
        }
    }
    Ok(())
}

/// `images`: the images, annotations, and GPU image kinds the investigation publishes.
fn images(json: bool) -> Result<()> {
    let current = investigation::current();
    let kinds = crate::views::kinds(current.package().unwrap_or("render_lab"))?;
    let annotation = |kind| match kind {
        crate::utility::annotations::AnnotationKind::Point => "point",
        crate::utility::annotations::AnnotationKind::ArrowSet => "arrow set",
    };
    if json {
        let images: Vec<_> = current
            .images()
            .iter()
            .map(|i| json!({"key": i.key, "doc": i.doc}))
            .collect();
        let annotations: Vec<_> = current
            .annotations()
            .iter()
            .map(|a| json!({"key": a.key, "kind": annotation(a.kind), "doc": a.doc}))
            .collect();
        let kinds: Vec<_> = kinds
            .iter()
            .map(|k| {
                let params: Vec<_> = k
                    .params
                    .iter()
                    .map(|p| json!({"key": p.key, "default": p.default}))
                    .collect();
                json!({"key": k.key, "size": k.size, "viewportAspect": k.viewport_aspect,
                    "module": k.module, "entry": k.entry, "params": params, "doc": k.doc})
            })
            .collect();
        println!(
            "{:#}",
            json!({"images": images, "annotations": annotations, "kinds": kinds})
        );
        return Ok(());
    }
    for image in current.images() {
        println!("{}", image.key);
        if !image.doc.is_empty() {
            println!("    {}", image.doc);
        }
    }
    for a in current.annotations() {
        let kind = annotation(a.kind);
        println!("{kind} {}", a.key);
        if !a.doc.is_empty() {
            println!("    {}", a.doc);
        }
    }
    for kind in kinds {
        let params: Vec<String> = kind
            .params
            .iter()
            .map(|p| {
                format!(
                    "{} = {}",
                    p.key,
                    p.default
                        .iter()
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect();
        println!(
            "kind {} ({}x{}{}, {} · {}): {}",
            kind.key,
            kind.size[0],
            kind.size[1],
            if kind.viewport_aspect {
                ", the viewport's shape"
            } else {
                ""
            },
            kind.module,
            kind.entry,
            params.join(", ")
        );
        if !kind.doc.is_empty() {
            println!("    {}", kind.doc);
        }
    }
    Ok(())
}

/// `packages`: each package's metadata, imports, exports, library, demos, series, and fields.
pub(super) fn packages(json: bool) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&crate::packages::report_json())?
        );
        return Ok(());
    }
    for m in crate::resources::packages() {
        let contact = m
            .contact
            .as_deref()
            .map(|c| format!(" <{c}>"))
            .unwrap_or_default();
        println!(
            "{}  by {}{contact}, {}  ({})",
            m.name, m.author, m.license, m.manifest
        );
        println!(
            "    import: {}",
            if m.imports.is_empty() {
                "-".to_string()
            } else {
                m.imports.join(", ")
            }
        );
        println!(
            "    export: {}",
            if m.exports.is_empty() {
                "-".to_string()
            } else {
                m.exports.join(", ")
            }
        );
        match crate::packages::library_report(m) {
            Some((file, Ok((handles, imports)))) => {
                println!("    library: {file}, handles: {}", handles.join(", "));
                if !imports.is_empty() {
                    println!("    resolved: {}", imports.join(", "));
                }
            }
            Some((file, Err(e))) if e.starts_with("waits") => println!("    library: {file}, {e}"),
            Some((file, Err(_))) => println!("    library: {file}, not loaded (above)"),
            None => {}
        }
        let status = crate::packages::status(m);
        for d in &m.optional_imports {
            let state = availability(d, &status);
            println!("    optional import {}: {state}", d.name);
        }
        for d in &m.dependencies {
            let state = availability(d, &status);
            let url = d.url.as_ref().map(|u| format!(", {u}")).unwrap_or_default();
            println!("    dependency {}: {state}{url}", d.name);
        }
        for key in &m.tools {
            let state =
                crate::packages::tools::problem(status.active().is_some()).unwrap_or("available");
            println!("    tool {}.{key} (python3): {state}", m.name);
        }
        for d in &m.demos {
            let narrates = d.narrates.as_ref().map(|p| format!(" (for {p})"));
            println!(
                "    demo {}{}: {}, {} + {}",
                d.key,
                narrates.unwrap_or_default(),
                d.title,
                d.timeline,
                d.audio
            );
        }
        for s in &m.series {
            println!(
                "    series {}: {}, parts {}",
                s.key,
                s.title_in("en"),
                s.parts.join(" -> ")
            );
        }
        field_lines(m);
    }
    unmounted_lines();
    Ok(())
}

/// The packages that wait, with what each misses, and those refused, with why: none of their content is mounted.
fn unmounted_lines() {
    for (m, missing) in crate::resources::waiting() {
        println!(
            "{}  by {}, {}  ({})  waiting",
            m.name, m.author, m.license, m.manifest
        );
        for missing in missing {
            println!("    waits: {}", missing.describe());
        }
    }
    for (name, error) in crate::resources::refused() {
        println!("{name}  refused");
        println!("    error: {error}");
    }
}

/// The fields of study a package declares, and the one it joins; a package with code that joins none is told
/// where its investigations go.
fn field_lines(m: &crate::packages::Package) {
    for f in &m.fields {
        let title = crate::i18n::package_text(&m.name, &f.title);
        println!(
            "    field {}: {title}, icon {}, order {}",
            f.key, f.icon, f.order
        );
    }
    match &m.field {
        Some(field) => println!("    in field: {field}"),
        None if m.library.is_some() => println!(
            "    in field: none, so its investigations are in the homepage's Other folder (`field = \"<package>.<key>\"` joins one)"
        ),
        None => {}
    }
}

/// `resources`: the built packages' resources and their sizes.
pub(super) fn resources(json: bool) -> Result<()> {
    let all = crate::resources::all();
    let size = |r: &crate::resources::Resource| std::fs::metadata(r.path()).ok().map(|m| m.len());
    if json {
        let list: Vec<serde_json::Value> = all
            .iter()
            .map(|r| serde_json::json!({"id": r.id(), "kind": r.kind(), "file": r.path(), "bytes": size(r), "built": r.built(), "license": r.license(), "manifest": r.manifest(), "source": r.source()}))
            .collect();
        println!("{}", serde_json::to_string_pretty(&list)?);
    } else {
        for r in all {
            let size = size(r)
                .map(|b| format!("{b:>10} B"))
                .unwrap_or_else(|| format!("{:>12}", "not built"));
            println!(
                "{:<44} {:<9} {size}  {:<36} {}",
                r.id(),
                r.kind(),
                r.license(),
                r.source()
            );
        }
    }
    Ok(())
}

/// `cook`: builds the checkout's packages beside the binary.
pub(super) fn cook() -> Result<()> {
    let Some(report) = crate::resources::build_packages()? else {
        bail!(
            "{} has no source packages (RENDER_LAB_ROOT or --root names a checkout)",
            crate::resources::root().display()
        )
    };
    for id in &report.produced {
        println!("built   {id}");
    }
    for package in &report.libraries {
        println!("library {package}");
    }
    for path in &report.removed {
        println!("removed {}", path.display());
    }
    for (package, missing) in &report.waiting {
        let why = crate::packages::Missing::describe_all(missing);
        println!("waiting {package}: {why}");
    }
    for (package, error) in &report.refused {
        println!("refused {package}: {error}");
    }
    println!(
        "{} built, {} up to date, in {}",
        report.produced.len(),
        report.kept,
        crate::resources::packages_dir().display()
    );
    Ok(())
}

/// `layout`: the WGSL records' layouts checked against the Rust ones.
fn layout(json: bool) -> Result<()> {
    let layouts = layout::parse_layouts(&shaders::layout_json()?)?;
    let checks = layout::check_all(&layouts);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({"wgsl": layouts, "checks": checks}))?
        );
    } else {
        for c in &checks {
            println!(
                "{:<16} {:>4} B  padding {:>3} B  {}",
                c.record,
                c.wgsl_size,
                c.padding_bytes,
                if c.ok {
                    "Rust = WGSL"
                } else {
                    "MISMATCH"
                }
            );
            for f in &c.fields {
                println!(
                    "    {:>4}  {:<22} {:<12} {:>3} B{}",
                    f.wgsl_offset,
                    f.name,
                    f.wgsl_type,
                    f.wgsl_size,
                    if f.ok {
                        ""
                    } else {
                        "  <-- mismatch"
                    }
                );
            }
        }
    }
    Ok(())
}

/// `text`: a package's text table in `locale` (its source texts when `sources`).
pub(super) fn text(package: &str, locale: &str, sources: bool) -> Result<()> {
    crate::i18n::set(
        crate::i18n::Locale::from_code(locale)
            .with_context(|| format!("unknown locale `{locale}`"))?,
    );
    let table: serde_json::Map<String, serde_json::Value> = if sources {
        crate::i18n::source_texts(package)
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.into()))
            .collect()
    } else {
        if crate::resources::find(&format!("{package}.text/en")).is_none() {
            bail!("no text table for package `{package}`");
        }
        crate::i18n::package_keys(package)
            .into_iter()
            .map(|k| (k.to_string(), crate::i18n::package_text(package, k).into()))
            .collect()
    };
    println!("{}", serde_json::to_string_pretty(&table)?);
    Ok(())
}

/// `story check`: a storyboard's cues checked, the report printed; exits 1 when it fails.
fn story_check(file: &Path, timeline: bool) -> Result<()> {
    let text = if file == std::path::Path::new("-") {
        std::io::read_to_string(std::io::stdin())?
    } else {
        std::fs::read_to_string(file)
            .with_context(|| format!("read story check input {}", file.display()))?
    };
    let report = crate::story::check(&text, timeline);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.ok {
        std::process::exit(1);
    }
    Ok(())
}

/// A dependency's or optional import's state, as `render-lab packages` prints it, from the package's `status`: one
/// its library does without or waits on (a package whose library is refused can be installed), else its own.
fn availability(
    d: &crate::packages::Dependency,
    status: &crate::packages::Status<()>,
) -> &'static str {
    use crate::packages::Status;
    match status {
        Status::Active { unavailable, .. } if unavailable.contains(&d.name) => {
            "unavailable, it does without it"
        }
        Status::Wait(missing) if missing.iter().any(|m| m.name == d.name) => {
            "unavailable to its library, which waits on it"
        }
        _ if d.available => "available",
        _ => "unavailable",
    }
}
