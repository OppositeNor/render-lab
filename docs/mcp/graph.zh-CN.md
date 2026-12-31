# 帧图与检查

[使用说明](../usage.zh-CN.md) · [English](graph.md)

以下工具用于检查已安装研究包的帧图，或渲染帧图的视图。每次独立调用都以 `--package` 运行一次
二进制文件；绘制类工具会打开自己的离屏查看器，不改动已打开的演示、参数和相机。图像工具返回的
第一个文本块包含原尺寸图片的 `originals` 路径，随后是 PNG 图像。原图文件保留到服务器退出。

| 工具 | 返回内容 |
| --- | --- |
| `frame_graph(package)` | 以渲染图形式返回帧：按顺序排列的 pass、各 pass 的读写、资源及其生命周期、被裁剪的节点，以及 WGSL 检查。与 `graph --json` 相同；命令以非零状态退出但输出检查结果 JSON 时仍保留该结果。 |
| `pass_source(package, node)` | pass 编译所用的 WGSL：入口点及其使用的声明，每段附带文件和行号。返回原始 WGSL 文本。 |
| `inspect(package, node, resource, show?, params?)` | 渲染节点之后某帧图资源的 PNG，与 `viewer-inspect:<node>.<resource>[/<show>][?<param>=<value>&...]` 页面一致。`params` 把参数名映射到数字或非空数字列表，也可以是查询字符串。 |
| `dag(package, demo?, nodes?)` | 把帧图渲染为 DAG，每张卡片显示该 pass 的结果，并标出指定节点。 |
| `graph_resources(package, demo?, nodes?)` | 把帧的每个资源渲染为卡片，展示帧结束时的状态，并标出指定节点。 |
| `performance(package, demo?)` | 返回 RPC `perf` JSON。打开演示时在开启计时的状态下稳定 16 帧，随后再绘制 60 帧；逐 pass 的均值和 p95 最多统计最近 30 个已测量帧，`lastMs` 是最后一个已测量帧，`totalsMs` 和 `framesMs` 保存收集到的 GPU 总耗时与最近的实际帧间隔。 |

`pass_source` 接受以 `-` 开头的节点名，例如 `--help`。`dag` 和 `graph_resources` 的 `nodes`
是可选帧图节点名列表。
