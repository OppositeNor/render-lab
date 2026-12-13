# Contributing to Render Lab

English | [简体中文](CONTRIBUTING.zh-CN.md)

Thank you for helping improve Render Lab. Contributions are welcome: bug reports, feature requests, fixes, new
investigations, stories, translations, and documentation. Render Lab is at an early stage, so its formats and APIs
may still change. For a large change, please open an issue to discuss it before you start the work.

## Creating an issue

Open an issue on [GitHub](https://github.com/OppositeNor/render-lab/issues/new). Before you write one, search the
[existing issues](https://github.com/OppositeNor/render-lab/issues?q=is%3Aissue) to check whether someone has already
reported it.

**A bug report** gives a maintainer what they need to reproduce the problem:

- what you did, what you expected, and what happened instead;
- the command you ran (for example `cargo run --release -- --package o3de_lighting`), and the investigation, demo, or
  timeline frame involved;
- your platform: the operating system, the GPU and its driver, and the graphics backend (Vulkan, Direct3D 12, or
  Metal);
- the commit you built (`git rev-parse --short HEAD`), or the release version;
- the error output or log, and an offscreen snapshot of the problem if it can be drawn (see
  [Using Render Lab](docs/usage.md#commands); for example `--snapshot out.png --page viewer`).

**A feature request** says what you want to do, why the lab cannot do it now, and, if you have one, how it might
work. For a new investigation, name the engine and the feature (or the paper), and the engine's license.

**A question** about how the lab or an investigation works is also welcome as an issue.

Labels such as `bug`, `enhancement`, `documentation`, and `question` sort the issues. A maintainer may add or change
them. Issues labelled `good first issue` are a good place to start.

Do not paste source code from an engine whose license does not allow publishing it into an issue, and do not include
keys, tokens, or other private data in logs.

## Submitting a pull request

1. **Fork** the repository and create a branch from `main` with a short, descriptive name, such as
   `fix-sdfgi-snapshot` or `docs-usage-camera`.
2. **Make the change.** Keep it focused: one problem or feature for each pull request, the smallest change that
   solves it, and no unrelated refactoring. Follow the rules in [`AGENTS.md`](AGENTS.md). They apply to people as
   well as to coding agents. The most important ones are:
   - Publish engine source, or code derived from it, only when the engine's license allows it. Code ported from an
     open-source engine keeps its copyright and is credited in [`THIRD_PARTY.md`](THIRD_PARTY.md).
   - The shared lab (`lab/`) never depends on an investigation. Feature-specific code reaches it through the
     `Investigation` trait from the investigation's own package in `packages/`.
   - Shaders are WGSL. Do not modify `vendor/`.
   - On-screen text is a key in the package's `text/en.ftl` and `text/zh-CN.ftl`. Add each new key to both languages.
   - A function holds at most 100 lines and a file at most 1400. Split it instead of raising the limits.
   - Rust is formatted by `cargo fmt --all`. Python type-annotates its parameters and returns.
3. **Check it** locally (see [BUILD.md](BUILD.md#verification)). The CI runs the same checks:

   ```bash
   cargo fmt --all --check
   cargo build --release --locked
   cargo clippy --release --locked --workspace --all-targets
   cargo test --release --locked --workspace
   python3 tools/check_sizes.py
   python3 tools/lamlet_fmt.py --check
   python3 tools/check_skills.py
   cargo run --release -- i18n --check
   ```

   The build and clippy must give no warnings. If the change affects what a frame shows, look at an offscreen
   snapshot of it before and after. A change to `lab/` or `packages/render_lab` changes every investigation's frames,
   so also check that other investigations still render the same (the frame identity check in `AGENTS.md`,
   `tools/frame_identity.py`; the CI runs it too). A commit that means to change what frames show says so with a
   `Frames: changed` trailer; the CI treats a change to the lab's version (`lab/Cargo.toml`) the same way.
4. **Commit** with messages that say what the change does, for example
   `SDFGI: a still drawn alone no longer depends on the stills before it`.
5. **Open the pull request** against `main`. In its description, say what it changes and why, link the issue it
   solves (`Fixes #4`), and list how you checked it. Add before-and-after snapshots for a visual change. Mark the
   pull request as a draft while it is not ready for review.

If you are a first-time contributor, add yourself to [`CONTRIBUTORS.md`](CONTRIBUTORS.md) in the same pull request,
following the [name list rules](docs/name-list-rules.md).

## Review

Every pull request is checked by the [CI](.github/workflows/ci.yml): formatting, the build without warnings, clippy,
the unit tests, the content and Python checks, offscreen renders on a software renderer, and the frame identity
check against the base branch (report-only for now). A failed check must be fixed before the pull request can be
merged.

**An automatic agent also reviews every pull request.** [CodeRabbit](https://www.coderabbit.ai/) (`coderabbitai`)
reads the change when the pull request is opened, posts a summary and a walkthrough of the files it changes, and
leaves review comments on the lines it finds problems with. It reviews again when you push new commits. Read its
comments as you would a reviewer's: fix what is right, and reply to explain what you do not change. You can talk to
it in a comment, for example by writing `@coderabbitai review` to ask for a new review or by replying to one of its
comments with a question.

The automatic review supports, but does not replace, the maintainer's. A maintainer reviews every pull request and
decides whether it is merged, and may ask for changes. Please keep the discussion on the pull request.

## Working with AI coding agents

You may use AI coding agents. The repository includes their rules in [`AGENTS.md`](AGENTS.md) and skills for its
common tasks in [`.agents/skills/`](.agents/skills); see [Working with AI agents](README.md#working-with-ai-agents). You
are responsible for every line you submit: read, check, and test an agent's work before you open the pull request.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE), as the rest of
Render Lab is. Third-party material keeps its own terms and is listed in [`THIRD_PARTY.md`](THIRD_PARTY.md).
