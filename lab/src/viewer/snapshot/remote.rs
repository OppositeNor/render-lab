//! `--page viewer-remote`: the viewer offscreen, served as remote control's live host (src/remote/live.rs) to a
//! client on the endpoint, as a window is between its redraws; the client's answers are checked.

use super::*;
use crate::platform::endpoint::{Connection, EndpointName};
use crate::readback::{read_rgba, readback_buffer, write_png};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};

/// Frames the viewer draws for the client before the check gives up.
const MOST_FRAMES: usize = 600;

/// The client's calls, in order, and what each answer must hold.
fn calls(package: &str, demo: &str) -> Vec<Value> {
    vec![
        json!({"method": "describe"}),
        json!({"method": "open", "params": {"package": package, "demo": demo}}),
        json!({"method": "step", "params": {"frames": 3}}),
        json!({"method": "read", "params": {"target": "frame", "format": "raw"}}),
        json!({"method": "read", "params": {"target": "view:nowhere"}}),
        json!({"method": "experiment", "params": {"file": "none.toml"}}),
        json!({"method": "wait", "params": {"frames": 2}}),
    ]
}

/// How the page's client names itself (`hello`).
const AGENT: &str = "viewer-remote";

/// Sends `calls` one at a time on `connection` and returns each answer; None for one the lab answered by
/// closing the connection.
fn send(connection: &mut Connection, calls: Vec<Value>) -> Result<Vec<Option<Value>>> {
    let mut reader = BufReader::new(connection.clone());
    let mut answers = Vec::new();
    for (id, mut call) in calls.into_iter().enumerate() {
        call["jsonrpc"] = json!("2.0");
        call["id"] = json!(id);
        let mut line = String::new();
        let sent = writeln!(connection, "{call}").and_then(|_| connection.flush());
        // A connection the lab closed answers nothing.
        if sent.is_err() || reader.read_line(&mut line).unwrap_or(0) == 0 {
            answers.push(None);
            continue;
        }
        answers.push(Some(serde_json::from_str(&line)?));
    }
    Ok(answers)
}

/// Names itself on the endpoint `name`, sends `calls` and returns each answer; then a second client is refused a
/// call before `hello` and the name in use (its two answers last, then whether it was closed).
fn client(name: EndpointName, calls: Vec<Value>) -> Result<Vec<Value>> {
    let mut connection = crate::platform::endpoint::connect(&name)?;
    let hello = send(
        &mut connection,
        vec![json!({"method": "hello", "params": {"name": AGENT}})],
    )?;
    anyhow::ensure!(
        hello[0]
            .as_ref()
            .is_some_and(|a| a["result"]["name"] == AGENT),
        "hello answered {hello:?}"
    );
    let mut answers: Vec<Value> = send(&mut connection, calls)?
        .into_iter()
        .map(|a| a.unwrap_or(Value::Null))
        .collect();
    let mut second = crate::platform::endpoint::connect(&name)?;
    let refused = send(
        &mut second,
        vec![
            json!({"method": "investigations"}),
            json!({"method": "hello", "params": {"name": AGENT.to_uppercase()}}),
            json!({"method": "describe"}),
        ],
    )?;
    answers.extend(refused.into_iter().map(|a| a.unwrap_or(Value::Null)));
    Ok(answers)
}

/// Draws frames of `app` as the window would, the remote polled before each, until `client` has its answers;
/// every frame read back for the remote, base64-encoded as `read` sends it.
fn serve(
    remote: &mut crate::remote::live::RemoteControl,
    app: &mut App,
    buffer: &wgpu::Buffer,
    client: &std::thread::JoinHandle<Result<Vec<Value>>>,
) -> Result<Vec<String>> {
    let mut read_back = Vec::new();
    for _ in 0..MOST_FRAMES {
        if client.is_finished() {
            return Ok(read_back);
        }
        let readback = remote.poll_viewer(app);
        app.render(Some(readback.as_ref().unwrap_or(buffer)))?;
        app.window.frames += 1;
        app.window.presented += 1;
        // A frame the remote read back: what its `read` may answer.
        if let Some(read) = readback.as_ref() {
            remote.drawn(app);
            let gpu = &app.renderer().gpu;
            let size = app.target_size();
            read_back.push(crate::rpc::image::base64(&read_rgba(
                &gpu.device,
                &gpu.queue,
                read,
                size,
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    anyhow::bail!("viewer remote: the client had no answers after {MOST_FRAMES} frames")
}

/// Each answer checked against what the viewer drew; what held, in order.
fn check(
    answers: &[Value],
    demo: &str,
    size: [u32; 2],
    read_back: &[String],
) -> Result<Vec<String>> {
    let mut held = Vec::new();
    let mut check = |ok: bool, what: String| -> Result<()> {
        anyhow::ensure!(ok, "viewer remote: {what}");
        held.push(what);
        Ok(())
    };
    let result = |i: usize| &answers[i]["result"];
    let error = |i: usize| &answers[i]["error"];
    check(
        result(0)["host"] == "live",
        format!("describe names the live host: {}", result(0)["host"]),
    )?;
    check(
        result(1)["demo"]["key"] == demo && result(1)["window"] == json!(size),
        format!("open selects {demo} in the window: {}", answers[1]),
    )?;
    check(
        result(2)["rendered"] == 3
            && matches!(
                (result(1)["frame"].as_u64(), result(2)["frame"].as_u64()),
                (Some(opened), Some(stepped)) if stepped > opened
            ),
        format!("step waits for the window's frames: {}", result(2)),
    )?;
    let data = result(3)["data"].as_str().unwrap_or_default();
    check(
        result(3)["width"] == size[0]
            && result(3)["height"] == size[1]
            && read_back.iter().any(|frame| frame == data),
        format!(
            "read is a frame the window drew ({}x{})",
            result(3)["width"],
            result(3)["height"]
        ),
    )?;
    check(
        error(4)["data"]["kind"] == "unknown-view",
        format!("an unknown view is refused: {}", error(4)),
    )?;
    check(
        error(5)["code"] == crate::rpc::protocol::code::APP_UNAVAILABLE,
        format!(
            "experiment is unavailable on the window: {}",
            error(5)["message"]
        ),
    )?;
    check(
        error(7)["code"] == crate::rpc::protocol::code::APP_UNNAMED,
        format!("a call before hello is refused: {}", error(7)["message"]),
    )?;
    check(
        error(8)["code"] == crate::rpc::protocol::code::APP_NAME_TAKEN
            && error(8)["data"]["connected"] == json!([AGENT])
            && answers[9].is_null(),
        format!(
            "a name in use is refused with the agents connected, and its connection closed: {}",
            error(8)["message"]
        ),
    )?;
    check(
        result(6)["waited"] == json!({"frames": 2})
            && matches!(
                (result(2)["frame"].as_u64(), result(6)["frame"].as_u64()),
                (Some(stepped), Some(waited)) if waited >= stepped + 2
            ),
        format!("wait waits for the window's frames: {}", result(6)),
    )?;
    Ok(held)
}

/// The viewer offscreen, served to a client on the remote endpoint: it opens the investigation's last
/// demonstration, steps, reads the frame, is refused an unknown view and an experiment, and waits for frames, and a
/// second client is refused before `hello` and with the name in use; the PNG is the last
/// frame drawn (`home --snapshot … --page viewer-remote`).
pub fn snapshot_remote(options: ViewerOptions, png: &std::path::Path) -> Result<()> {
    let (mut app, gpu, size) = offscreen_app(
        ViewerOptions {
            settings: None,
            ..options
        },
        None,
    )?;
    let defaults = app.default_state(app.model.shot().demo);
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(defaults)),
    ));
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 2)?;
    let mut runtime = Runtime::default();
    let remote = &mut runtime.remote;
    remote.set_enabled(true);
    // The PNG shows the agent tag expanded, the client's name in it.
    crate::remote::tag::set_expanded(true);
    let endpoint = remote
        .endpoint()
        .ok_or_else(|| anyhow::anyhow!("viewer remote: remote control did not start"))?;
    let investigation = investigation::current();
    let demo = investigation.demos().last().expect("a demonstration").key();
    let calls = calls(crate::investigations::package_of(investigation), demo);
    let client = std::thread::spawn(move || client(endpoint, calls));
    let served = serve(remote, &mut app, &buffer, &client);
    remote.set_enabled(false);
    crate::remote::tag::set_expanded(false);
    let read_back = served?;
    let answers = client
        .join()
        .map_err(|_| anyhow::anyhow!("viewer remote: the client panicked"))??;
    let held = check(&answers, demo, size, &read_back)?;
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    check_inspector_capture(&mut app, &buffer)?;
    eprintln!(
        "viewer remote: {} ({}x{}); every check held: {}",
        png.display(),
        size[0],
        size[1],
        held.join("; ")
    );
    Ok(())
}

/// A read between redraws must leave the graph inset bound to the image the viewer presented.
fn check_inspector_capture(app: &mut App, buffer: &wgpu::Buffer) -> Result<()> {
    use crate::feature::graph::{INSPECTOR, inspect};
    let mut shot = app.model.shot().clone();
    inspect(&mut shot, Some("composite.hdr".to_owned()));
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(shot)),
    ));
    settle(app, buffer, 1)?;
    let before = app
        .renderer()
        .read_inspection(INSPECTOR)
        .ok_or_else(|| anyhow::anyhow!("viewer remote: missing graph inset"))?;
    anyhow::ensure!(
        app.inspection("overlay.overlay".to_owned()).is_some(),
        "viewer remote: missing inspector capture"
    );
    anyhow::ensure!(
        app.renderer()
            .inspected()
            .contains(&(INSPECTOR.to_owned(), "composite.hdr".to_owned()))
            && app.renderer().read_inspection(INSPECTOR) == Some(before),
        "viewer remote: inspection replaced the graph inset"
    );
    Ok(())
}
