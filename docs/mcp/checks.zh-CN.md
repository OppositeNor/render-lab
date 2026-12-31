# 检查报告

[配置](../usage.zh-CN.md#mcp) · [查询](queries.zh-CN.md) · [English](checks.md)

每项检查都在文本块中返回 JSON。客户端支持时，还会在 `structuredContent` 中返回同一份数据。
查看 `passed`、退出码 `exitCode`、命令行报告 `report` 和问题列表 `problems`。
检查失败时，工具会设置 `isError` 并保留检查结果。每个问题都包含说明和检查器提供的位置。
翻译问题可能给出语言和文本键，数学场景问题可能给出场景和帧，脚本错误可能给出文件、行和列。

只有 `selftest` 需要等待 GPU。其他检查可以在渲染期间运行。
路径指服务器上的本地路径。用 `list_investigations` 选择包。

| 工具 | 参数 |
| --- | --- |
| `selftest` | 传入 `package`，可选时间轴文件路径 `timeline`。比较过程最多运行十分钟。 |
| `script_check` | 传入 `package`，检查脚本并列出钩子。原有的 `check_scripts` 返回纯文本。 |
| `math_check` | 传入 `package`，可选场景名 `scene` 和时间轴文件路径 `timeline`。 |
| `formulas` | 传入非空列表 `files`，每项是 Fluent 文件或时间轴的路径。 |
| `i18n_check` | 传入 `{}`，检查已安装的翻译和字体覆盖范围。 |
| `story_check` | 传入 `package`，再从 `document` 和 `timeline` 中选一个，值为 JSON 对象或 JSON 文本。工具将其写入标准输入。 |
| `lamlet` | `mode` 为 `ir` 时，在 `document` 中传入 Lamlet 源码，可选 `keys`。为 `vocab` 时，传入模块名 `name` 和数组 `keys`。两种模式均可传入 `package` 和从模块名映射到文件路径的 `imports`。 |

用以下参数调用 `story_check`。指令带有源文件位置，因此诊断信息会指向分镜脚本的第 9 行。

```json
{
  "package": "godot_ssr",
  "document": {
    "renderLabStory": 1,
    "cues": [{
      "source": {"file": "storyboard.lam", "line": 9, "column": 2},
      "key": {"params": {"noSuchValue": 1}}
    }]
  }
}
```
