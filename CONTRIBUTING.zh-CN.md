# 为 Render Lab 做贡献

[English](CONTRIBUTING.md) | 简体中文

感谢你帮助改进 Render Lab。我们欢迎各种贡献：问题报告、功能请求、修复、新的研究、故事、翻译和文档。Render Lab
还处于早期阶段，它的格式和 API 仍可能变化。较大的改动请先开一个 issue 讨论，再开始动手。

## 创建 issue

在 [GitHub](https://github.com/OppositeNor/render-lab/issues/new) 上创建 issue。动笔之前，先搜索
[已有的 issue](https://github.com/OppositeNor/render-lab/issues?q=is%3Aissue)，看看是否已经有人报告过。

**问题报告**要给维护者复现问题所需的信息：

- 你做了什么，预期是什么，实际发生了什么；
- 你运行的命令（例如 `cargo run --release -- --package o3de_lighting`），以及涉及的研究、演示或时间线帧；
- 你的平台：操作系统、GPU 及其驱动，以及图形后端（Vulkan、Direct3D 12 或 Metal）；
- 你构建的提交（`git rev-parse --short HEAD`），或发布版本；
- 错误输出或日志；如果问题能画出来，再附上一张离屏截图（见 [使用 Render Lab](docs/usage.zh-CN.md#命令)；例如
  `--snapshot out.png --page viewer`）。

**功能请求**要说明你想做什么、实验室现在为什么做不到，如果有想法，再说说它可以怎样实现。新研究的请求请写明引擎和功能
（或论文），以及引擎的许可证。

关于实验室或某个研究如何工作的**疑问**，也欢迎以 issue 提出。

issue 按 `bug`、`enhancement`、`documentation`、`question` 等标签分类，维护者可能会添加或修改标签。标有
`good first issue` 的 issue 适合作为起点。

不要把许可证不允许公开的引擎源码贴进 issue，也不要在日志里留下密钥、令牌或其他私人数据。

## 提交 pull request

1. **Fork** 仓库，从 `main` 创建一个名称简短、能说明用途的分支，例如 `fix-sdfgi-snapshot` 或 `docs-usage-camera`。
2. **完成改动。** 保持专注：每个 pull request 只解决一个问题或一个功能，用最小的改动解决它，不重构无关的代码。遵守
   [`AGENTS.md`](AGENTS.md) 中的规则，它们对人和编程智能体同样适用。其中最重要的是：
   - 只有在引擎的许可证允许时，才能公开引擎源码或由它派生的代码。从开源引擎移植的代码保留原版权，并在
     [`THIRD_PARTY.md`](THIRD_PARTY.md) 中注明。
   - 共享实验室（`lab/`）从不依赖某个研究。功能相关的代码由研究自己在 `packages/` 中的包，通过 `Investigation`
     trait 接入实验室。
   - 着色器使用 WGSL。不要修改 `vendor/`。
   - 屏幕上的文字是包的 `text/en.ftl` 和 `text/zh-CN.ftl` 中的键。每个新键都要加到两种语言里。
   - 一个函数最多 100 行，一个文件最多 1400 行。超出时拆分，而不是放宽限制。
   - Rust 代码用 `cargo fmt --all` 格式化。Python 要为参数和返回值标注类型。
3. 在本地**检查**（见 [BUILD.zh-CN.md](BUILD.zh-CN.md#验证)）。CI 运行同样的检查：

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

   构建和 clippy 不能有任何警告。如果改动影响画面，请在改动前后各看一张离屏截图。对 `lab/` 或 `packages/render_lab`
   的改动会影响每个研究的画面，所以还要检查其他研究的渲染结果是否不变（`AGENTS.md` 中的帧一致性检查，
   `tools/frame_identity.py`；CI 也会运行它）。有意改变画面的提交，请用 `Frames: changed` trailer 说明；改动实验室版本号（`lab/Cargo.toml`）的提交，CI 也同样对待。
4. **提交**时，用提交信息说明改动做了什么，例如 `SDFGI: a still drawn alone no longer depends on the stills before it`。
5. 向 `main` **发起 pull request**。在描述中说明它改了什么、为什么改，链接它解决的 issue（`Fixes #4`），并列出你是
   怎样检查的。画面上的改动请附上改动前后的截图。还没准备好接受审查时，把 pull request 标为草稿。

如果你是第一次贡献，请在同一个 pull request 中按照[名单规则](docs/name-list-rules.zh-CN.md)把自己加入
[`CONTRIBUTORS.md`](CONTRIBUTORS.md)。

## 审查

每个 pull request 都由 [CI](.github/workflows/ci.yml) 检查：格式、无警告的构建、clippy、单元测试、内容和 Python
检查，软件渲染器上的离屏渲染，以及与基础分支对比的帧一致性检查（目前只报告）。检查失败时，必须先修复，
pull request 才能合并。

**每个 pull request 还会由一个自动智能体审查。** [CodeRabbit](https://www.coderabbit.ai/)（`coderabbitai`）在 pull
request 打开时阅读改动，发布一份摘要和对所改文件的逐一说明，并在它发现问题的代码行上留下审查评论。你推送新的提交后，它
会再审查一次。请像对待审查者一样对待它的评论：对的就修复，不打算改的就回复说明原因。你也可以在评论中和它交流，例如写
`@coderabbitai review` 请它重新审查，或者回复它的某条评论提出问题。

自动审查是维护者审查的辅助，而不是替代。每个 pull request 都由维护者审查，由维护者决定是否合并，维护者也可能要求修改。
请把讨论留在 pull request 中。

## 与 AI 编程智能体协作

你可以使用 AI 编程智能体。仓库在 [`AGENTS.md`](AGENTS.md) 中写明了它们的规则，并在
[`.agents/skills/`](.agents/skills) 中为常见任务提供了技能；见 [与 AI 智能体协作](README.zh-CN.md#与-ai-智能体协作)。
你对提交的每一行负责：发起 pull request 之前，请阅读、检查并测试智能体的工作。

## 许可证

你的贡献与 Render Lab 的其余部分一样，以 [MIT 许可证](LICENSE) 授权，提交贡献即表示你同意这一点。第三方材料保留其自身的
条款，并列在 [`THIRD_PARTY.md`](THIRD_PARTY.md) 中。
