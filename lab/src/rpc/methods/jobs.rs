//! The jobs' methods: experiments and self-tests run as child processes, their status, and cancelling them. A
//! job's notifications go to the connection that started it.

use super::{Ctx, missing, optional_str, optional_u64, params_object, required_str};
use crate::rpc::hub::Reply;
use crate::rpc::protocol::{RpcError, code};
use serde_json::{Map, Value, json};

/// A job id from `job.status`/`job.cancel`: a whole number of at least one.
fn job_id(map: Option<&Map<String, Value>>) -> Result<u64, RpcError> {
    let id = optional_u64(map, "id")?.ok_or_else(|| missing("id"))?;
    if id == 0 {
        return Err(RpcError::invalid_params(
            "`id` is at least 1",
            "parameter-type",
        ));
    }
    Ok(id)
}

/// The package a job is for: its parameter, or the open investigation's, or `--package`.
fn package_for(cx: &Ctx, given: Option<&str>) -> Result<String, RpcError> {
    cx.lab.package_arg(&*cx.host, given).ok_or_else(|| {
        RpcError::invalid_params(
            "name a package, or open an investigation first",
            "missing-parameter",
        )
    })
}

/// A path a job writes or reads: absolute or relative to the current directory as given, else relative to the
/// lab's root (a resource key stays as it is).
fn job_path(given: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(given);
    if path.is_absolute() || path.exists() {
        return path.to_path_buf();
    }
    let rooted = crate::resources::root().join(path);
    if rooted.exists() {
        rooted
    } else {
        path.to_path_buf()
    }
}

/// The folder a job writes into when the client does not name one.
fn job_dir(kind: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    crate::resources::root()
        .join("build")
        .join("rpc")
        .join(format!("{kind}-{}-{stamp}", std::process::id()))
}

fn job_error(message: String) -> RpcError {
    RpcError::app(code::APP_IO, "io", message, Value::Null)
}

pub(super) fn experiment_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["package", "file", "out"])?;
    let file = required_str(map, "file")?;
    let package = package_for(cx, optional_str(map, "package")?.as_deref())?;
    let out = optional_str(map, "out")?
        .map(|given| job_path(&given))
        .unwrap_or_else(|| job_dir("experiment"));
    let file = job_path(&file);
    let args = vec![
        "--package".to_string(),
        package,
        "experiment".to_string(),
        file.display().to_string(),
        "--out".to_string(),
        out.display().to_string(),
    ];
    let job = cx
        .lab
        .jobs
        .start("experiment", args, out, None, Some(cx.conn))
        .map_err(job_error)?;
    Ok(Reply::Now(json!({"job": job, "kind": "experiment"})))
}

pub(super) fn selftest_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["package", "timeline", "workDir", "ffmpeg"])?;
    let package = package_for(cx, optional_str(map, "package")?.as_deref())?;
    let out = job_dir("selftest");
    let report = out.join("selftest.json");
    let work = optional_str(map, "workDir")?
        .map(|given| job_path(&given))
        .unwrap_or_else(|| out.join("work"));
    let mut args = vec![
        "--package".to_string(),
        package,
        "selftest".to_string(),
        "--report".to_string(),
        report.display().to_string(),
        "--work-dir".to_string(),
        work.display().to_string(),
    ];
    if let Some(timeline) = optional_str(map, "timeline")? {
        args.push("--timeline".to_string());
        args.push(job_path(&timeline).display().to_string());
    }
    if let Some(ffmpeg) = optional_str(map, "ffmpeg")? {
        args.push("--ffmpeg".to_string());
        args.push(job_path(&ffmpeg).display().to_string());
    }
    let job = cx
        .lab
        .jobs
        .start("selftest", args, out, Some(report), Some(cx.conn))
        .map_err(job_error)?;
    Ok(Reply::Now(json!({"job": job, "kind": "selftest"})))
}

pub(super) fn job_status_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["id"])?;
    let id = job_id(map)?;
    cx.lab
        .jobs
        .status(id, cx.conn)
        .map(|status| Reply::Now(status.json()))
        .ok_or_else(|| {
            RpcError::app(
                code::APP_UNKNOWN_JOB,
                "unknown-job",
                format!("no job {id}"),
                json!({"id": id}),
            )
        })
}

pub(super) fn job_cancel_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["id"])?;
    let id = job_id(map)?;
    let cancelled = cx.lab.jobs.cancel(id, cx.conn);
    // The job's state after the request: still `running` (and `cancelling`) until its child is killed and reaped.
    let Some(status) = cx.lab.jobs.status(id, cx.conn) else {
        return Err(RpcError::app(
            code::APP_UNKNOWN_JOB,
            "unknown-job",
            format!("no job {id}"),
            json!({"id": id}),
        ));
    };
    let json = status.json();
    Ok(Reply::Now(json!({
        "id": id,
        "cancelled": cancelled,
        "state": json["state"],
        "cancelling": json["cancelling"],
    })))
}
