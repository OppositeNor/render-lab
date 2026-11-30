#[test]
fn an_experiment_in_lamlet_reads_as_its_toml() {
    // The Lamlet file goes to a fresh directory, named as file_toml reads its binding (`bias-sweep` binds `biasSweep`).
    let dir = std::env::temp_dir().join(format!("render-lab-experiment-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bias-sweep.lam");
    let lam = r#"A bias swept, with and without its filter, against no bias.

$[Import* std]

$[# _biases [% {' 0.02 0.05 0.1 0.2}]]

$[# biasSweep {.
    name "bias-sweep"
    description "A bias swept, with and without its filter, against no bias."
    investigation "example/feature"
    demo "room"
    resolution {' 1280 720}
    frames 2
    warmup 30
    repeats 30
    metrics {' "gpu_ms" "mse" "psnr" "ssim" "flip" "luminance"}
    base {. values {. viewMode "final"}}
    reference {. values {. bias false}}
    sweep {' {. values {. biasAmount _biases}}}
    variant {' {. name "no-filter" values {. biasFilter false}}}}]
"#;
    std::fs::write(&path, lam).unwrap();
    let read = super::file_toml(&path);
    std::fs::remove_dir_all(&dir).unwrap();
    let toml = r#"name = "bias-sweep"
description = "A bias swept, with and without its filter, against no bias."
investigation = "example/feature"
demo = "room"
resolution = [1280, 720]
frames = 2
warmup = 30
repeats = 30
metrics = ["gpu_ms", "mse", "psnr", "ssim", "flip", "luminance"]
[base.values]
viewMode = "final"
[reference.values]
bias = false
[[sweep]]
values = { biasAmount = [0.02, 0.05, 0.1, 0.2] }
[[variant]]
name = "no-filter"
values = { biasFilter = false }
"#;
    assert_eq!(
        Experiment::parse(&read.unwrap()).unwrap(),
        Experiment::parse(toml).unwrap()
    );
}

use super::*;

const FILE: &str = r#"
name = "rays"
demo = "room"
resolution = [320, 180]
frames = 4
metrics = ["psnr", "gpu_ms"]
[camera]
yaw = 30.0
[base.values]
energy = 1.0
[reference]
frames = 32
[reference.values]
rays = "128"
[[sweep]]
values = { rays = ["4", "8"], bias = [0.5, 1.0] }
[[sweep]]
zip = true
values = { a = [1, 2], b = [3, 4] }
[[variant]]
name = "off"
values = { energy = 0.0 }
"#;

#[test]
fn parse_and_expand() {
    let e = Experiment::parse(FILE).unwrap();
    assert_eq!(
        (e.name.as_str(), e.resolution, e.frames, e.repeats),
        ("rays", [320, 180], 4, 3)
    );
    assert_eq!(e.metrics, ["psnr", "gpu_ms"]);
    assert_eq!(e.camera.get("camera.yaw"), Some(&serde_json::json!(30.0)));
    assert_eq!(e.reference.as_ref().unwrap().frames, Some(32));
    let runs = e.runs();
    let names: Vec<&str> = runs.iter().map(|r| r.name.as_str()).collect();
    // base, the 2 × 2 grid (keys in order), the zipped pair, the variant.
    assert_eq!(
        names,
        [
            "base",
            "bias=0.5,rays=4",
            "bias=0.5,rays=8",
            "bias=1.0,rays=4",
            "bias=1.0,rays=8",
            "a=1,b=3",
            "a=2,b=4",
            "off"
        ]
    );
    assert_eq!(runs[1].values.get("energy"), Some(&serde_json::json!(1.0)));
    assert_eq!(runs[7].values.get("energy"), Some(&serde_json::json!(0.0)));
    let reference = e.reference_values().unwrap();
    assert_eq!(
        (reference.get("rays"), reference.get("energy")),
        (
            Some(&serde_json::json!("128")),
            Some(&serde_json::json!(1.0))
        )
    );
}

#[test]
fn round_trip() {
    let e = Experiment::parse(FILE).unwrap();
    let again = Experiment::parse(&e.to_toml()).unwrap();
    assert_eq!(e, again);
}

#[test]
fn errors() {
    assert!(
        Experiment::parse("nme = 1")
            .unwrap_err()
            .to_string()
            .contains("unknown field `nme`")
    );
    assert!(
        Experiment::parse("metrics = [\"psnrr\"]")
            .unwrap_err()
            .to_string()
            .contains("unknown metric")
    );
    // A resource of the frame's graph in place of the frame, read back as written.
    let e = Experiment::parse("[inspect]\nof = \"blurCS.blur\"\nshow = \"ramp\"\nvalues = { range = [0.0, 4.0], channel = 2 }\n").unwrap();
    let i = e.inspect.as_ref().unwrap();
    assert_eq!(
        (i.of.as_str(), i.show.as_deref(), i.values["range"].clone()),
        ("blurCS.blur", Some("ramp"), vec![0.0, 4.0])
    );
    assert_eq!(Experiment::parse(&e.to_toml()).unwrap(), e);
    assert!(Experiment::parse("[inspect]\nof = \"a.b\"\nshow = \"rainbow\"\n").is_err());
    assert!(Experiment::parse("[inspect]\nof = \"a.b\"\nvalues = { gain = 1 }\n").is_err());
    assert!(Experiment::parse("[[sweep]]\nvalues = { a = [] }").is_err());
    assert!(Experiment::parse("[[sweep]]\nzip = true\nvalues = { a = [1], b = [1, 2] }").is_err());
    assert!(Experiment::parse("[[variant]]\nname = \"base\"").is_err());
    assert_eq!(file_name(" my test/1 "), "my-test-1");
}
