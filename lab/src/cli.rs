//! The command line: without a command it opens the homepage, where an
//! engine and a feature are chosen and the interactive viewer is opened.
//! `render` records a timeline deterministically, `selftest` verifies the
//! renderer and the investigation's content, and `viewer-autotest` tests the
//! viewer's controls. The binary (src/main.rs in the repository) calls
//! `main`; the investigations come from the packages' libraries
//! (src/investigations.rs).

use crate::home;
use crate::investigation::Investigation;
use crate::investigations;
use crate::investigations::package_of;
use crate::text::DEFAULT_UI_SCALE;
use crate::{investigation, layout, media, record, shaders, viewer};
use anyhow::{Context, Result, bail};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use std::path::{Path, PathBuf};

mod math_check;
mod report;
mod run;
use report::*;
use run::*;

#[derive(Parser)]
#[command(
    name = "render-lab",
    version,
    about = "Illustrated investigations of game-engine features: homepage, viewer, recorder, and verification"
)]
struct Cli {
    /// The package whose investigation to use, by name (`godot_voxelgi`; default: the first installed one;
    /// `--list` lists them). A package that holds several takes `<package>:<engine>/<feature>`.
    #[arg(
        long = "package",
        id = "chosen_package",
        value_name = "PACKAGE",
        global = true
    )]
    package: Option<String>,
    /// List the packages that hold investigations (the values `--package` takes), with each
    /// investigation's path and title, and exit.
    #[arg(long)]
    list: bool,
    /// The lab's root, where its packages are (default:
    /// RENDER_LAB_ROOT, or the repository's directory).
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    /// How the code panel draws pseudo-code listings this run, whatever the
    /// settings say: blocks or text (default: the settings' in the homepage
    /// and its viewer; blocks in recordings and self-tests).
    #[arg(long, global = true, value_parser = parse_listing_style)]
    listing_style: Option<crate::pseudocode::Style>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Speak JSON-RPC 2.0 to one offscreen session over stdin/stdout: open a demonstration, set its values and
    /// camera, step frames, read images and inspected resources, query the frame graph and GPU times, reload
    /// edited content, and run experiments and self-tests as jobs (`describe` lists the methods).
    Rpc {
        /// Also listen on the remote endpoint, so agents of this user can connect (a discovery file says where);
        /// they share the session with stdin, whose end still ends it.
        #[arg(long)]
        listen: bool,
    },
    /// Open the homepage (the default): choose an engine and a feature.
    Home {
        #[arg(long, default_value_t = 1600)]
        width: u32,
        #[arg(long, default_value_t = 900)]
        height: u32,
        /// Size of the text and panels relative to the video's.
        #[arg(long, default_value_t = DEFAULT_UI_SCALE)]
        ui_scale: f32,
        /// Render the homepage offscreen to this PNG instead of opening a window.
        #[arg(long)]
        snapshot: Option<PathBuf>,
        /// The page the snapshot shows: title, title-card (the title without the photosensitivity warning over it), fields (a folder per field of study), select, config, trial (the Config page's countdown),
        /// packages (every package with its status: active, waiting, or refused),
        /// starting (the homepage's loading page, while the title's scene loads), loading (the
        /// viewer's loading page, while the current investigation's first scene loads), viewer (the
        /// viewer on its first demonstration, with the dock), viewer:<demo> (the viewer on that demonstration), or viewer-timeline (the viewer playing
        /// the investigation's first timeline, with its bar), viewer:<demo>?<key>=<value>&… (that demonstration with values set through the dock's path), viewer-timeline@<frame>[+<frames>] (that timeline
        /// played from a frame, one frame per render, its last frame saved), viewer-diagram (that timeline paused on its first 2D
        /// scene with an image, the image's panel zoomed in), viewer-sources (paused on its first sources card),
        /// viewer-layout (the viewer's windows moved, docked, and resized; the layout written beside the PNG as .toml), or
        /// viewer-scene[:<entity>][@move|rotate|scale] (the Scene window open, an entity selected, its gizmo dragged), or
        /// viewer-camera (the camera's modes driven through the input handlers and checked: orbit, pan, fly), or
        /// viewer-remote (the viewer served to a client on the remote endpoint as a window is, its answers checked), or
        /// viewer-free[:<demo>] (the free camera on: the main camera and its view cone seen from beside it), or
        /// viewer-help[:viewport|entity|graph] (the help card open: what that context accepts), or
        /// select-knowledge (the selection page with the chosen feature's knowledge graph full screen),
        /// or a page of a viewer feature's (src/feature/; --help lists them).
        #[arg(long, default_value = "title")]
        page: String,
        /// Check the homepage's controls offscreen and write a JSON report.
        #[arg(long)]
        autotest: Option<PathBuf>,
        /// Remote control this run, whatever the settings say: on or off. With it on, agents of this user may
        /// drive the window through its endpoint (src/remote/; `rpc_check.py --attach`). Snapshots and
        /// autotests never listen, except the `viewer-remote` snapshot, which listens for its own check and
        /// ignores this flag.
        #[arg(long, value_parser = parse_on_off)]
        remote: Option<bool>,
        /// Where the lab draws: in a window, or headless (offscreen on a GPU of its own, no window or display
        /// needed; nothing is shown, and agents drive it through remote control, `rpc_check.py --attach
        /// --headless`). Snapshots and autotests draw offscreen whatever this says.
        #[arg(long, value_enum, default_value_t = crate::window::WindowMode::Windowed)]
        window: crate::window::WindowMode,
    },
    /// The investigation's scripted test of the viewer's controls, in a window. Only an investigation
    /// that offers one (`Investigation::viewer_test`) has it; for any other it fails before a window opens.
    ViewerAutotest {
        /// The JSON report to write.
        #[arg(long)]
        report: PathBuf,
        /// Also test timeline playback on this timeline.
        #[arg(long)]
        timeline: Option<PathBuf>,
        #[arg(long, default_value_t = DEFAULT_UI_SCALE)]
        ui_scale: f32,
        #[arg(long, default_value_t = 1600)]
        width: u32,
        #[arg(long, default_value_t = 900)]
        height: u32,
    },
    /// Render a timeline frame by frame and stream it to FFmpeg.
    Render {
        #[arg(long)]
        timeline: PathBuf,
        /// Video file to write (omit to only write snapshots).
        #[arg(long)]
        output: Option<PathBuf>,
        /// Frame range START:END (END exclusive).
        #[arg(long)]
        frames: Option<String>,
        /// Render this many frames before START without writing them, so a range rendered on its own starts with the
        /// same history (last frame's image, landed read-backs) as a whole render (a video split into parallel chunks).
        #[arg(long, default_value_t = 0)]
        warmup: u64,
        /// Frame size: WIDTHxHEIGHT, or 720p, 1080p, 1440p, 2160p (4k)
        /// (default: the timeline's, 1080p for the storyboards' videos).
        #[arg(long, value_parser = parse_resolution)]
        resolution: Option<[u32; 2]>,
        /// Comma-separated frame indices to save as PNG.
        #[arg(long, value_delimiter = ',')]
        snapshot: Vec<u64>,
        #[arg(long)]
        snapshot_dir: Option<PathBuf>,
        /// Write a JSON summary (text sizes, label checks, timing).
        #[arg(long)]
        report: Option<PathBuf>,
        /// The encoder: h264 (x264), h264-nvenc (the GPU's NVENC), ffv1, or rawvideo.
        #[arg(long, default_value = "h264")]
        codec: String,
        /// x264's CRF, or NVENC's constant quantiser.
        #[arg(long, default_value_t = 18)]
        crf: u32,
        /// x264's preset (NVENC uses p7).
        #[arg(long, default_value = "medium")]
        preset: String,
        #[arg(long)]
        ffmpeg: Option<PathBuf>,
        /// Draw each frame's index as a binary stamp (for ordering tests).
        #[arg(long)]
        frame_stamp: bool,
    },
    /// Run the GPU and layout verification suite.
    Selftest {
        #[arg(long)]
        report: PathBuf,
        /// Also check labels and text for every scene beat of this timeline.
        #[arg(long)]
        timeline: Option<PathBuf>,
        /// Where its files go: target/selftest in a checkout, else a folder beside the report named after it
        /// (`--report out/o3de.json`: out/o3de-selftest), used again by the next run with that report.
        #[arg(long)]
        work_dir: Option<PathBuf>,
        #[arg(long)]
        ffmpeg: Option<PathBuf>,
    },
    /// List the series the packages provide (src/packages.rs, `Series`): each
    /// one's parts in order, the investigation and narrated timelines of each,
    /// and check that a part's audience knows what the parts before it teach
    /// (and that no part teaches again what an earlier one taught).
    Series {
        #[arg(long)]
        json: bool,
    },
    /// Check the current investigation's knowledge graph (lab/src/knowledge.rs:
    /// render_lab's topics and its package's, its chapters, its audience) and
    /// print its audience split: the level, the known topics used directly
    /// above it, and what the story teaches.
    Knowledge {
        #[arg(long)]
        json: bool,
        /// The audience's known topics instead of the stored ones (keys or
        /// full names, comma-separated): try an audience before writing it.
        #[arg(long, value_delimiter = ',')]
        known: Vec<String>,
        /// Also list the nearby audiences (one level topic added, or one
        /// known topic removed), fewest carries first.
        #[arg(long)]
        levels: bool,
    },
    /// Print the current investigation's frame as a render graph
    /// (lab/src/graph/): its nodes in execution order with what each reads
    /// and writes, its resources with their lifetimes, and the culled nodes;
    /// checks the declarations against the WGSL (fails on a problem).
    Graph {
        /// Write the graph in Graphviz's language to this file.
        #[arg(long)]
        dot: Option<PathBuf>,
        /// Print it as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print the WGSL a frame-graph pass is compiled from (lab/src/shader_source.rs): its entry points and the
    /// declarations they use, each piece under its file and line, as the full-screen DAG's source view shows it.
    PassSource {
        /// The node's name in the frame graph (`render-lab graph --json`).
        node: String,
        /// Print JSON: the module, its entry points, and each piece's file, line, and text.
        #[arg(long)]
        json: bool,
    },
    /// Measure the frame's GPU time per pass in an offscreen session: opens and settles the demonstration,
    /// draws sixty more frames, and prints the RPC `perf` view (per-pass mean and p95 over up to the latest 30
    /// measured frames and the last measured frame, plus recent GPU totals and wall-clock intervals).
    Performance {
        /// The demonstration's key (default: the investigation's first).
        #[arg(long)]
        demo: Option<String>,
        /// Print it as JSON (the same fields as the RPC `perf` method).
        #[arg(long)]
        json: bool,
    },
    /// List the current investigation's values (lab/src/values.rs): the
    /// keys its dock, timelines, and stories set, with each one's type,
    /// default, range, unit, labels, and what it is.
    Values {
        #[arg(long)]
        json: bool,
        /// Only the values with this label.
        #[arg(long)]
        label: Option<String>,
        /// Only the values whose keys start with this scope (`camera`).
        #[arg(long)]
        scope: Option<String>,
    },
    /// Run an experiment headless (src/research.rs): its reference, then each
    /// run (the base, its sweeps, its variants), timed per pass and measured
    /// against the reference; writes the results, images, and a manifest of
    /// what ran into `--out`. The file format is in src/experiment.rs.
    Experiment {
        /// An experiment file, or a package's resource by full key (`godot_voxelgi.experiment/bias`).
        file: String,
        /// The directory to write the results into.
        #[arg(long)]
        out: Option<PathBuf>,
        /// List the runs and stop.
        #[arg(long)]
        dry_run: bool,
        /// With --dry-run, print the plan as JSON.
        #[arg(long)]
        json: bool,
    },
    /// The current investigation's story: `keys`, what its cues may set.
    #[command(subcommand)]
    Story(StoryCommand),
    /// List the current investigation's choices (`#[derive(Choice)]` enums),
    /// their options, and the WGSL constants the lab writes for its shaders
    /// (its package's `build/generated/<name>.wgsl`) whenever it loads it.
    Choices {
        #[arg(long)]
        json: bool,
    },
    /// List the current investigation's actions (lab/src/actions.rs): what a
    /// story starts with `run=<key>` and stops with `stop=<key>`, and the
    /// arguments it gives them (`run.<argument>=…`); and its click handlers,
    /// which a story gives an image (`imageClick=<key>`).
    Actions {
        #[arg(long)]
        json: bool,
    },
    /// List the current investigation's clips (lab/src/clip.rs): the animations its scripts declare, which a
    /// story plays (`play…` at a word, `playOver…` over a range's words) and a demonstration's Play plays;
    /// each one's length and tracks, with their keyframes' times and values.
    Clips {
        #[arg(long)]
        json: bool,
    },
    /// List the images the current investigation publishes for a story to
    /// show (`{inset "<key>"}`), and the image kinds its package's shaders
    /// define (`{inset "<name>"} {imageFrom "<kind>"}`, their parameters
    /// `image.<param>`, GPU
    /// images), and the points and arrow sets its story's arrows and labels
    /// can name; a story can also show a PNG resource by its key.
    Images {
        #[arg(long)]
        json: bool,
    },
    /// List installed package tools and their availability.
    Tools {
        #[arg(long)]
        json: bool,
    },
    /// Run a package tool by package.key or by its unique key. Use -- before tool arguments.
    Tool {
        key: String,
        #[arg(last = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// List the installed packages: each one's status and what it misses,
    /// metadata, imports, optional imports, exports, dependencies, library, and demos.
    Packages {
        #[arg(long)]
        json: bool,
    },
    /// List the resources the built packages declare: full key, kind, the
    /// size of its file (or that it is not built yet), license, and source.
    Resources {
        #[arg(long)]
        json: bool,
    },
    /// Build the source checkout's packages into `packages/` beside the
    /// binary (what every launch from a checkout does first), and report it.
    Cook,
    /// Print the Rust and WGSL layouts of the displayed records.
    Layout {
        #[arg(long)]
        json: bool,
    },
    /// Report the text tables of every package, per language: the keys a language's own table lacks (shown in a
    /// fallback language), the texts equal to English's (often fine: technical terms), and the characters the
    /// bundled fonts cannot draw. Prints JSON; with --check, fails on a missing key of a complete language or a
    /// character without a glyph.
    I18n {
        #[arg(long)]
        check: bool,
    },
    /// Print a package's text table in one language, as the lab resolves it: a JSON object of key → text (a
    /// message with variables as Fluent writes them missing, `{$seconds}`). The video builder reads tables so.
    Text {
        package: String,
        #[arg(long, default_value = "en")]
        locale: String,
        /// The package's source table instead (`text/sources/<locale>.ftl`: the source index's text in another
        /// language, along the locale's fallback chain; empty in English, the index's own).
        #[arg(long)]
        sources: bool,
    },
    /// Typeset every formula in these files (Fluent text tables, timelines) and check the lab's limits: glyphs of at least 24 px, display
    /// formulas at most 546 px wide. Prints a JSON report; fails on a problem.
    Formulas {
        #[arg(long, required = true, num_args = 1..)]
        check: Vec<PathBuf>,
    },
    /// Lamlet and lamlet-present, from the versions the lab pins (src/script/): `ir`, `vocab`. Every
    /// document may import `std`, `content`, `present`, and render_lab's package `render_lab`. Diagnostics go to
    /// stderr with the document's line, and the exit status is 1.
    #[command(subcommand)]
    Lamlet(LamletCommand),
    /// The investigation's scripts (src/script/runtime.rs): its package's `script/…` resources, which the lab runs
    /// while it draws and records.
    #[command(subcommand)]
    Script(ScriptCommand),
}

#[derive(Subcommand)]
enum ScriptCommand {
    /// Check the scripts and list their hooks (overlays, click handlers, actions, animations); fails with the
    /// first diagnostic.
    Check,
    /// Check the math scenes' motion and layout (src/math/check.rs): each demonstration's Play clip, or with
    /// --timeline every frame of a story's math beats, sampled; fails on pops, double draws, dead steps, small
    /// text, overlaps, mobs outside the frame, and errors.
    Math {
        /// Only this math scene (its binding, `toyMath`).
        #[arg(long)]
        scene: Option<String>,
        /// A built timeline (a narration package's build/timelines/<lang>/timeline.json) whose math beats to check instead.
        #[arg(long)]
        timeline: Option<PathBuf>,
        /// Print what each scene draws at this time (a demonstration's seconds, a timeline's frame) instead.
        #[arg(long)]
        at: Option<f64>,
    },
    /// The Lamlet packages a script may import besides `std` (the runtime library, the generated values package,
    /// the natives' stubs), for reading and for editors; with NAME, that one package's source.
    Stubs { name: Option<String> },
}

#[derive(Subcommand)]
enum StoryCommand {
    /// The keys a storyboard's cues may set, as JSON (src/script/keys.rs): the vocabulary key list
    /// `render-lab lamlet vocab` turns into the investigation's cue package.
    Keys,
    /// The key list with what writing each needs (src/script/keys.rs `schema`): a value's type, unit, range,
    /// default, and doc; the attribute and function of each key; and what the vocabulary leaves out (options that
    /// make no Lamlet name, keys whose function name another has), each with the `attr` that still writes it.
    Schema,
    /// The keys a storyboard's headings take (src/script/keys.rs `heading_keys`, also in `keys`), or with
    /// --translation its translation's, as a key list for `lamlet ir --keys`; needs no investigation.
    Headings {
        #[arg(long)]
        translation: bool,
    },
    /// Check untimed cues as JSON, without speech or a GPU; `-` reads stdin.
    /// With --timeline, check a complete measured timeline instead.
    Check {
        file: PathBuf,
        #[arg(long)]
        timeline: bool,
    },
}

#[derive(Subcommand)]
enum LamletCommand {
    /// The document's IR as JSON, its prose read as CommonMark (`lamlet build --to ir --prose commonmark`).
    Ir {
        file: PathBuf,
        #[arg(long = "import", value_name = "NAME=PATH", value_parser = parse_import)]
        packages: Vec<(String, PathBuf)>,
        /// Check every cue attribute against these keys, and read every heading's attributes by them (lamlet-present's
        /// key list, `--keys` on `lamlet present`'s commands; `render-lab story keys` writes the lab's).
        #[arg(long)]
        keys: Option<PathBuf>,
        /// Write it to this file instead of stdout.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// The cue vocabulary package NAME from a host's keys (`lamlet present vocab`), checked with the packages.
    Vocab {
        name: String,
        keys: PathBuf,
        #[arg(long = "import", value_name = "NAME=PATH", value_parser = parse_import)]
        packages: Vec<(String, PathBuf)>,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// A document's static top-level binding NAME as the TOML document the lab's readers take (src/script/data.rs):
    /// what a `.lam` content file (a scene) is read as.
    Toml {
        file: PathBuf,
        name: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

fn parse_import(value: &str) -> Result<(String, PathBuf), String> {
    let (name, path) = value.split_once('=').ok_or("expected NAME=PATH")?;
    Ok((name.to_string(), PathBuf::from(path)))
}

/// `render-lab [--package <name>] lamlet …`; an error is a diagnostic (or a file's error) for stderr. The lab's
/// natives (src/script/natives.rs) check names against `investigation`, the one given.
fn lamlet(
    command: LamletCommand,
    investigation: Option<&'static dyn crate::investigation::Investigation>,
) -> Result<(), String> {
    use crate::script;
    let read = |given: Vec<(String, PathBuf)>| -> Result<Vec<script::Package>, String> {
        script::packages(
            given
                .iter()
                .map(|(name, path)| script::Package::read(name, path))
                .collect::<Result<_, _>>()?,
        )
    };
    let write = |out: Option<PathBuf>, text: String| -> Result<(), String> {
        match out {
            Some(path) => {
                std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
            }
            None => {
                print!("{text}");
                Ok(())
            }
        }
    };
    match command {
        LamletCommand::Ir {
            file,
            packages,
            keys,
            out,
        } => {
            let keys = keys
                .map(|k| std::fs::read_to_string(&k).map_err(|e| format!("{}: {e}", k.display())))
                .transpose()?;
            write(
                out,
                script::ir(&file, &read(packages)?, investigation, keys.as_deref())?,
            )
        }
        LamletCommand::Toml { file, name, out } => {
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            write(
                out,
                script::data::toml(&file.display().to_string(), &text, &name)?,
            )
        }
        LamletCommand::Vocab {
            name,
            keys,
            packages,
            out,
        } => {
            let json =
                std::fs::read_to_string(&keys).map_err(|e| format!("{}: {e}", keys.display()))?;
            write(
                out,
                script::vocab(&name, &json, &read(packages)?)
                    .map_err(|e| format!("{}: {e}", keys.display()))?,
            )
        }
    }
}

/// `render-lab --package <name> script …`.
fn script(
    command: ScriptCommand,
    investigation: &'static dyn crate::investigation::Investigation,
) -> Result<(), String> {
    use crate::script::runtime;
    match command {
        ScriptCommand::Check => {
            let hooks = runtime::check()?;
            if hooks.is_empty() {
                println!("{}: no scripts with hooks", investigation.path());
            }
            for h in hooks {
                println!("{h}");
            }
            Ok(())
        }
        ScriptCommand::Math {
            scene,
            timeline,
            at,
        } => math_check::run(scene.as_deref(), timeline.as_deref(), at),
        ScriptCommand::Stubs { name } => {
            let (_, sources) = runtime::engine(investigation)?;
            match name {
                Some(name) => {
                    let p = sources
                        .packages
                        .iter()
                        .find(|p| p.name == name)
                        .ok_or_else(|| format!("no package `{name}`"))?;
                    print!("{}", p.source);
                }
                None => {
                    for p in &sources.packages {
                        println!("{}\t{}", p.name, p.file);
                    }
                    if !sources.skipped.is_empty() {
                        println!(
                            "values left out of the values package (their names are taken): {}",
                            sources.skipped.join(", ")
                        );
                    }
                }
            }
            Ok(())
        }
    }
}

/// `--resolution`: a 16:9 preset by its height, or WIDTHxHEIGHT (even, for
/// FFmpeg's yuv420p).
fn parse_on_off(value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("`{value}`: on or off")),
    }
}

fn parse_listing_style(value: &str) -> Result<crate::pseudocode::Style, String> {
    crate::pseudocode::Style::from_key(value).ok_or_else(|| format!("`{value}`: text or blocks"))
}

fn parse_resolution(value: &str) -> Result<[u32; 2], String> {
    let size = match value.to_ascii_lowercase().as_str() {
        "720p" => [1280, 720],
        "1080p" => [1920, 1080],
        "1440p" => [2560, 1440],
        "2160p" | "4k" => [3840, 2160],
        other => {
            let (w, h) = other
                .split_once('x')
                .ok_or("expected WIDTHxHEIGHT or 720p, 1080p, 1440p, 2160p")?;
            [
                w.parse().map_err(|_| format!("bad width `{w}`"))?,
                h.parse().map_err(|_| format!("bad height `{h}`"))?,
            ]
        }
    };
    if size.iter().any(|&n| !(2..=8192).contains(&n) || n % 2 != 0) {
        return Err(format!(
            "{}x{}: width and height are even, from 2 to 8192",
            size[0], size[1]
        ));
    }
    Ok(size)
}

/// What the binary tells the lab.
pub struct App {
    /// The investigation whose scene the homepage shows behind every page
    /// (`engine/feature`); the first one if no package provides it.
    pub title: &'static str,
}

/// Runs the command line; the binary's `main`.
pub fn main(app: App) -> Result<()> {
    crate::logger::init();
    // `--page`'s help lists the lab's features' pages too (src/feature/).
    let pages = format!(
        "{}\n\nThe viewer's features' pages: {}; and the pages of the packages' features.",
        Cli::command()
            .find_subcommand("home")
            .and_then(|c| c.get_arguments().find(|a| a.get_id() == "page"))
            .and_then(|a| a.get_long_help().or(a.get_help()))
            .map(|h| h.to_string())
            .unwrap_or_default(),
        crate::feature::page_help()
    );
    let command =
        Cli::command().mut_subcommand("home", |c| c.mut_arg("page", |a| a.long_help(pages)));
    let cli = Cli::from_arg_matches(&command.get_matches()).unwrap_or_else(|e| e.exit());
    if let Some(root) = &cli.root {
        crate::resources::set_root(root.clone());
    }
    if let Some(style) = cli.listing_style {
        crate::pseudocode::force_style(style);
    }
    investigations::set_title(app.title);
    let manifest_dir = crate::resources::root().to_path_buf();
    if cli.list {
        let all = investigations::all();
        if all.is_empty() {
            println!("no investigation is installed");
        }
        let unavailable = investigations::unavailable();
        let listed = all.iter().chain(unavailable.iter().map(|(i, _)| i));
        let width = listed
            .clone()
            .map(|i| package_of(*i).len())
            .max()
            .unwrap_or(0);
        let paths = listed.map(|i| i.path().len()).max().unwrap_or(0);
        for i in all {
            println!(
                "{:width$}  {:paths$}  {} ({})",
                package_of(*i),
                i.path(),
                i.title(),
                i.engine().name
            );
        }
        for (i, why) in &unavailable {
            // An investigation whose package requires what this machine lacks: listed, with why it cannot run.
            println!(
                "{:width$}  {:paths$}  {} (unavailable: {why})",
                package_of(*i),
                i.path(),
                i.title()
            );
        }
        return Ok(());
    }
    let command = cli.command.unwrap_or(Command::Home {
        width: 1600,
        height: 900,
        ui_scale: DEFAULT_UI_SCALE,
        snapshot: None,
        page: "title".into(),
        autotest: None,
        remote: None,
        window: crate::window::WindowMode::Windowed,
    });
    if let Some(name) = cli.package.as_deref()
        && matches!(command, Command::Text { .. } | Command::Series { .. })
    {
        // Package reports need no default investigation, but an explicit selector must resolve.
        choose(Some(name), false)?;
    }
    // Lamlet runs before an investigation is chosen, unless one is given for its natives to check against.
    let command = match command {
        Command::Lamlet(command) if cli.package.is_none() => {
            if let Err(e) = lamlet(command, None) {
                eprintln!("{}", e.trim_end());
                std::process::exit(1);
            }
            return Ok(());
        }
        // The session chooses its investigation at `open`; nothing is selected before the client asks.
        Command::Rpc { listen } => {
            return crate::rpc::run(crate::rpc::Options {
                default_package: cli.package,
                listen,
            });
        }
        // The package reports and the cook need no investigation: they list what waits or is refused when none can run.
        Command::Tools { json } => return crate::packages::tools::list(json),
        Command::Tool { key, args } => return crate::packages::tools::run(&key, args),
        Command::Packages { json } => return packages(json),
        Command::Resources { json } => return resources(json),
        Command::Text {
            package,
            locale,
            sources,
        } => return text(&package, &locale, sources),
        Command::Series { json } => return series(json),
        Command::Cook => return cook(),
        command => command,
    };
    let chosen = choose(cli.package.as_deref(), command.draws())?;
    run(command, chosen, &manifest_dir)
}

impl Command {
    /// Whether the command draws frames on the GPU, which an investigation that cannot run here must not.
    fn draws(&self) -> bool {
        matches!(
            self,
            Command::Rpc { .. }
                | Command::Home { .. }
                | Command::ViewerAutotest { .. }
                | Command::Render { .. }
                | Command::Selftest { .. }
                | Command::Experiment { .. }
                | Command::Performance { .. }
        )
    }
}

/// The investigation the package `name` holds (`<package>:<engine>/<feature>` when it holds several; the first
/// installed when None), made the current one; one that cannot run here only for a command that does not `draw`.
fn choose(name: Option<&str>, draw: bool) -> Result<&'static dyn Investigation> {
    let every = investigations::every();
    let chosen = match name {
        None => *investigations::all()
            .first()
            .context("no investigation is installed")?,
        Some(name) => investigations::held(name, &every)?,
    };
    // One that cannot run here says why for a command that draws, and is checked for one that does not.
    if draw && let Some(why) = investigations::unavailable_reason(chosen) {
        bail!(
            "package `{}` cannot run on this machine: it {why}",
            package_of(chosen)
        );
    }
    investigation::set(chosen);
    Ok(chosen)
}

/// The `graph` command: print the frame's graph; fail if its declarations
/// do not compile or do not match the WGSL.
fn graph(
    chosen: &'static dyn investigation::Investigation,
    dot: Option<&std::path::Path>,
    json: bool,
) -> Result<()> {
    let report = crate::graph::GraphReport::of(chosen)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report.json())?);
    } else {
        print!("{}", report.graph.text());
        if !report.index.passes.is_empty() {
            println!("engine passes ({}):", chosen.engine().name);
            for pass in &report.index.passes {
                println!(
                    "  {:32} {} [{}]",
                    pass.lab,
                    pass.engine,
                    pass.sources.join(", ")
                );
            }
        }
    }
    if let Some(path) = dot {
        std::fs::write(path, report.graph.dot())
            .with_context(|| format!("write {}", path.display()))?;
        eprintln!("wrote {}", path.display());
    }
    if !report.problems.is_empty() {
        bail!(
            "{} problem(s):\n  {}",
            report.problems.len(),
            report.problems.join("\n  ")
        );
    }
    Ok(())
}

/// `render-lab series`: each series, its parts, and the knowledge they carry from one to the next.
fn series(json: bool) -> Result<()> {
    let mut rows = Vec::new();
    let mut problems = Vec::new();
    let all: Vec<_> = crate::resources::series().collect();
    if !json && all.is_empty() {
        println!("no package provides a series");
    }
    for (package, series) in all {
        let mut parts = Vec::new();
        if !json {
            println!(
                "{}.{}: {} ({} parts)",
                package.name,
                series.key,
                series.title_in("en"),
                series.parts.len()
            );
        }
        // Each part's graph, and what the parts before it taught (by topic name).
        let mut taught: Vec<(usize, String)> = Vec::new();
        for (k, part) in series.parts.iter().enumerate() {
            let investigation = crate::investigations::all()
                .iter()
                .copied()
                .find(|i| i.package() == Some(part.as_str()));
            let timelines = crate::resources::timelines(part).len();
            match investigation {
                Some(_) if json => (),
                Some(i) => println!(
                    "  part {}: {part}: {} ({}), {timelines} narrated timeline(s)",
                    k + 1,
                    i.title(),
                    i.path()
                ),
                None => problems.push(format!(
                    "{}: part {} (`{part}`) provides no investigation",
                    series.key,
                    k + 1
                )),
            }
            let counts = series_knowledge(&series.key, k + 1, part, &mut taught, &mut problems)?;
            if json {
                let knowledge = counts.map(|(teaches, known)| {
                    serde_json::json!({
                        "teaches": teaches, "knownFromEarlierParts": known
                    })
                });
                parts.push(serde_json::json!({"package": part, "title": investigation.map(|i| i.title()),
                    "path": investigation.map(|i| i.path()), "timelines": timelines, "knowledge": knowledge}));
            } else if let Some((teaches, known)) = counts {
                println!(
                    "    teaches {teaches} topic(s); its audience knows {known} the parts before it taught"
                );
            } else {
                println!("    no knowledge graph");
            }
        }
        if json {
            rows.push(
                serde_json::json!({"package": package.name, "key": series.key,
                "title": series.title_in("en"), "parts": parts}),
            );
        }
    }
    if json {
        println!(
            "{:#}",
            serde_json::json!({"series": rows, "problems": problems})
        );
    } else {
        for p in &problems {
            println!("problem: {p}");
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        bail!("{} problem(s) in the series", problems.len())
    }
}

/// Count the topics a part teaches and the ones it knows from earlier parts.
fn series_knowledge(
    key: &str,
    number: usize,
    part: &str,
    taught: &mut Vec<(usize, String)>,
    problems: &mut Vec<String>,
) -> Result<Option<(usize, usize)>> {
    let Some(graph) = crate::knowledge::load(part) else {
        return Ok(None);
    };
    let graph = graph.map_err(anyhow::Error::msg)?;
    let audience = graph.audience();
    for (earlier, topic) in taught.iter() {
        let Some(i) = graph.nodes.iter().position(|n| &n.id == topic) else {
            continue;
        };
        if audience.relevant.get(i).copied().unwrap_or(false) && !audience.is_known(i) {
            let why = if audience.teach.contains(&i) || audience.level.contains(&i) {
                "teaches it again"
            } else {
                "does not know it"
            };
            problems.push(format!("{}: part {} (`{part}`) needs `{topic}`, which part {earlier} teaches, and {why} (add it to its audience's `known`)", key, number));
        }
    }
    let teaches: Vec<usize> = audience
        .level
        .iter()
        .chain(&audience.teach)
        .copied()
        .collect();
    let known = taught
        .iter()
        .filter(|(_, t)| {
            graph
                .nodes
                .iter()
                .position(|n| &n.id == t)
                .is_some_and(|i| audience.is_known(i))
        })
        .count();
    let count = teaches.len();
    for i in teaches {
        if !taught.iter().any(|(_, t)| t == &graph.nodes[i].id) {
            taught.push((number, graph.nodes[i].id.clone()));
        }
    }
    Ok(Some((count, known)))
}

/// Check the investigation's knowledge graph and describe the selected audience.
fn knowledge(
    chosen: &'static dyn investigation::Investigation,
    known: &[String],
    levels: bool,
    json: bool,
) -> Result<()> {
    let package = chosen
        .package()
        .context("this investigation has no package")?;
    let graph = match crate::knowledge::load(package) {
        None => bail!("{package} has no knowledge graph (no `knowledge` resource of its own)"),
        Some(graph) => graph.map_err(|e| anyhow::anyhow!(e))?,
    };
    let edges: usize = graph.nodes.iter().map(|n| n.requires.len()).sum();
    let known: Vec<usize> = if known.is_empty() {
        graph.known.clone()
    } else {
        known
            .iter()
            .map(|k| graph.find(k).with_context(|| format!("no topic `{k}`")))
            .collect::<Result<_>>()?
    };
    let names = |list: &[usize]| {
        list.iter()
            .map(|&i| graph.nodes[i].key.as_str())
            .collect::<Vec<_>>()
    };
    let p = graph.partition_for(&known);
    let relevant = p.relevant.iter().filter(|r| **r).count();
    let known_count = p.known.iter().filter(|k| **k).count();
    let level = names(&p.level);
    let teach = names(&p.teach);
    let carried = names(&p.carried());
    if !json {
        println!(
            "{package}: {} topics, {edges} requirements, {} chapters; acyclic, transitively reduced, every topic reaches a base",
            graph.nodes.len(),
            graph.chapters.len()
        );
        if let Some(profile) = &graph.profile {
            println!("audience: {profile}");
        }
        println!(
            "relevant {relevant}, known {known_count}, level {}, to teach {}, carries {}",
            level.len(),
            teach.len(),
            p.carries.len()
        );
        println!("level: {}", level.join(", "));
        println!("to teach: {}", teach.join(", "));
        println!(
            "carried (known, used directly above the level): {}",
            carried.join(", ")
        );
    }
    let mut chapters = Vec::new();
    for c in &graph.chapters {
        let context = graph.context(&[c.number]);
        let own = |list: &[usize]| {
            names(
                &list
                    .iter()
                    .copied()
                    .filter(|&i| context[i])
                    .collect::<Vec<_>>(),
            )
        };
        let (level, teach) = (own(&p.level), own(&p.teach));
        if json {
            chapters.push(serde_json::json!({"number": c.number, "level": level, "teach": teach}));
        } else {
            println!(
                "chapter {}: level {}; teaches {}",
                c.number,
                level.join(", "),
                teach.join(", ")
            );
        }
    }
    let nearby = if levels {
        nearby_audiences(&graph, &known, json)
    } else {
        Vec::new()
    };
    let demos: Vec<&str> = chosen.demos().iter().map(|d| d.key()).collect();
    let mut problems = graph.check(&demos);
    // Trying an audience, the stored one's problems do not apply.
    if known != graph.known {
        problems.retain(|p| p.contains("no demonstration"));
    }
    if json {
        let mut report = serde_json::json!({"package": package, "topics": graph.nodes.len(), "requirements": edges,
            "profile": graph.profile, "relevant": relevant, "known": known_count, "level": level, "teach": teach,
            "carries": p.carries.len(), "carried": carried, "chapters": chapters, "problems": problems});
        if levels {
            report["nearby"] = nearby.into();
        }
        println!("{report:#}");
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

fn nearby_audiences(
    graph: &crate::knowledge::Graph,
    known: &[usize],
    json: bool,
) -> Vec<serde_json::Value> {
    let mut nearby = Vec::new();
    if !json {
        println!("nearby audiences (carries):");
    }
    for n in crate::knowledge::neighbours(
        &graph.requires(),
        &graph.bases(),
        &graph.chapter_needs(),
        known,
    ) {
        let q = graph.partition_for(&n.known);
        let topic = &graph.nodes[n.node].key;
        if json {
            nearby.push(
                serde_json::json!({"topic": topic, "added": n.added, "carries": n.carries,
                    "level": q.level.len(), "teach": q.teach.len()}),
            );
        } else {
            println!(
                "  {}{topic} ({}): level {}, to teach {}",
                if n.added {
                    "+"
                } else {
                    "-"
                },
                n.carries,
                q.level.len(),
                q.teach.len()
            );
        }
    }
    nearby
}
