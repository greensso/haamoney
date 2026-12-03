# haamoney

> 用 Rust 写的终端 AI 编程助手 —— 在命令行里与大模型结对编程，让它读文件、改代码、跑命令、搜网页。

`haamoney` 是一个轻量的命令行 Agent：它把大模型（支持 OpenAI 兼容格式与 Anthropic 格式）的对话能力和一组本地工具
（读/写/改文件、glob、grep、bash、网页搜索与抓取）组合起来，让模型可以在当前工作目录里真正动手干活。
整个工程只有 6 个源文件，全部带 Rust 学习级别的逐行中文注释，因此也适合当作阅读/学习 Rust 的实战项目。

- 包名：`haamoney` · 版本：`0.1.0` · Edition：`2021`
- 依赖极少、无异步运行时（同步阻塞 + 线程），单文件级别易读
- 15 个单元测试全部离线可跑

---

## 特性

- **多轮工具调用**：模型可以连续调用多个工具（读文件 → 改代码 → 运行测试），直到给出最终答复。
- **本地文件读写**：`read`（带行号、支持 offset/limit 分页）、`write`、`edit`（唯一匹配校验，`all=true` 全量替换）。
- **代码检索**：`glob` 按模式查找文件（按修改时间排序）、`grep` 按正则搜索内容。
- **执行命令**：`bash` 工具实时捕获 stdout/stderr，30 秒超时保护。
- **联网能力**：`web_search` 聚合 360 / 必应 / DuckDuckGo 并用 RRF（Reciprocal Rank Fusion）融合排序；
  `web_fetch` 抓取网页、清洗为可读文本，支持 `<meta refresh>` / JS 跳转与最多 3 次重定向跟随。
- **多模型支持**：内置 DeepSeek、NVIDIA、Anthropic 等供应商配置，支持 OpenAI 兼容与 Anthropic 两种 API 格式，运行时可用 `/model` 命令切换。
- **配置文件**：`~/.haamoney/config.json` 管理供应商、模型、API Key 环境变量名、API 类型等，无需每次设置环境变量。
- **终端体验**：彩色 ANSI 输出、终端宽度自适应分隔线、3D 字符 Logo（`HAAMONEY`）、工具调用与结果的紧凑预览。
- **Windows 友好**：自动探测并解码 GBK 等非 UTF-8 输出。

## 环境要求

- Rust stable（建议 1.75+）与 Cargo
- 对应供应商的 API Key（通过环境变量提供，变量名在配置文件中指定）
- 可访问对应供应商的 API 端点；`web_search` 需要能访问搜索引擎

## 快速开始

```bash
git clone <repo-url> haamoney
cd haamoney
cargo run
```

首次运行会在 `~/.haamoney/config.json` 创建默认配置，包含 DeepSeek、NVIDIA、Anthropic 三个供应商示例。
编辑该文件，填入你的 API Key 对应的环境变量名（如 `DEEPSEEK_API_KEY`、`ANTHROPIC_API_KEY` 等），
并在终端中设置该环境变量：

```powershell
# PowerShell 示例（DeepSeek）
$env:DEEPSEEK_API_KEY="sk-xxxxxxxx"
cargo run
```

```bash
# bash / zsh 示例（Anthropic）
export ANTHROPIC_API_KEY="sk-ant-xxxxxxxx"
cargo run
```

发布构建（开启 LTO 并剥离符号，见 `Cargo.toml` 的 `[profile.release]`）：

```bash
cargo build --release
./target/release/haamoney      # Windows: target\release\haamoney.exe
```

## 使用

启动后进入 REPL，提示符为 `❯`，显示 3D Logo 与系统信息：

```
▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ ▀▀▀▀▀▀▀ 
▌█░░░█▐ ▌░███░▐ ▌░███░▐ ▌█░░░█▐ ▌░███░▐ ▌█░░░█▐ ▌█████▐ ▌█░░░█▐ 
...

欢迎使用 haamoney —— 终端 AI 编程助手

版本:     v0.1.0
操作系统:  windows (windows)
架构:      x86_64
供应商:    deepseek
API 类型:  OpenAI
模型:      deepseek-chat
API 地址:  https://api.deepseek.com/v1
API Key:   $DEEPSEEK_API_KEY
工作目录:  F:\......
```

内置命令：

| 输入 | 作用 |
|------|------|
| `/c` | 清空对话历史 |
| `/q` 或 `exit` | 退出程序（`Ctrl+D` / 空输入 EOF 亦可退出） |
| `/model` | 显示当前模型与可用供应商列表 |
| `/model <provider>` | 切换到指定供应商（使用其默认模型） |
| `/model <provider> <model>` | 切换到指定供应商并使用指定模型 |

一次交互中，模型可能连续调用多个工具，终端会以绿色 `⏺ ToolName(args)` 显示调用、
以灰色 `⎿ result` 显示结果预览（首行截断 60 字符，其余行数会标注 `+N lines`）。

## 工具一览

| 工具 | 参数 | 说明 |
|------|------|------|
| `read` | `path`, `offset?`, `limit?` | 读取文件，输出带 4 位宽行号，支持分页 |
| `write` | `path`, `content` | 覆盖写入文件 |
| `edit` | `path`, `old`, `new`, `all?` | 字符串替换；`old` 非唯一时报错，`all=true` 替换全部 |
| `glob` | `pat`, `path?` | 按 glob 模式查找文件，按修改时间排序 |
| `grep` | `pat`, `path?` | 递归搜索正则，最多返回 50 条结果 |
| `bash` | `cmd` | 执行 shell 命令（Windows 用 `cmd /C`，Unix 用 `sh -c`），30 秒超时 |
| `web_search` | `query`, `max_results?` | 多引擎搜索（360 / 必应 / DuckDuckGo）并 RRF 融合排序，`max_results` 默认 5、取值 1–10 |
| `web_fetch` | `url`, `max_chars?` | 抓取网页并提取可读文本，默认截断 6000 字符，最多跟随 3 次重定向 |

工具定义集中在 `src/tools.rs` 的 `TOOL_DEFS` 表中，`schema()` 生成 OpenAI 格式 schema，`schema_anthropic()` 生成 Anthropic 格式 schema。

## 配置文件

位置：`~/.haamoney/config.json`（Windows: `%USERPROFILE%\.haamoney\config.json`）

```json
{
  "provider": "deepseek",
  "providers": [
    {
      "name": "deepseek",
      "api_type": "openai",
      "base_url": "https://api.deepseek.com/v1",
      "api_key_env": "DEEPSEEK_API_KEY",
      "default_model": "deepseek-chat"
    },
    {
      "name": "anthropic",
      "api_type": "anthropic",
      "base_url": "https://api.anthropic.com",
      "api_key_env": "ANTHROPIC_API_KEY",
      "default_model": "claude-3-5-sonnet-20241022"
    }
  ],
  "model": null,
  "temperature": 0.7,
  "max_tokens": 4096,
  "api_type": null
}
```

- `provider`：当前使用的供应商名称
- `providers`：供应商列表，每个包含 `name`、`api_type`（`openai`/`anthropic`）、`base_url`、`api_key_env`（环境变量名）、`default_model`
- `model`：可选，覆盖供应商的默认模型
- `api_type`：可选，全局覆盖 API 类型
- 修改配置后重启生效，或运行时用 `/model` 命令临时切换（仅当前会话生效）

## 项目结构

```
haamoney/
├── Cargo.toml           # 项目清单与依赖
├── Cargo.lock
├── README.md            # 本文件：快速上手
├── Wiki.md              # 详细设计文档：模块职责、数据结构、Rust 学习要点
├── src/
│   ├── main.rs          # 入口：Logo、REPL 循环、结果渲染、多轮工具调度、/model 命令
│   ├── api.rs           # API 层：Block/Message 模型、OpenAI/Anthropic 双格式请求与响应解析
│   ├── config.rs        # 配置层：~/.haamoney/config.json 读取、ProviderConfig、ApiType
│   ├── tools.rs         # 工具层：TOOL_DEFS、schema()/schema_anthropic()、run_tool() 及各工具实现
│   ├── web.rs           # Web 层：多引擎搜索 + RRF 融合 + HTML 清洗 + 重定向处理
│   └── ansi.rs          # ANSI 颜色 / 样式常量
└── tests/
    └── fixtures/        # 解析测试用的 HTML 样本
```

一次对话的数据流：

```
用户输入 → Message::User 入栈
        → api::call_api(messages, model, base_url, api_key, api_type) ──HTTP──> 模型 API
        → 解析出 Vec<Block>
        → Text 块直接渲染；ToolUse 块交由 tools::run_tool 执行
        → 结果作为 Message::ToolResults 入栈，回到上一步继续
        → 没有工具调用时结束本轮
```

## 开发

```bash
cargo fmt                                  # 格式化
cargo clippy --all-targets                 # 静态检查
cargo test                                 # 运行单元测试（15 个，可离线运行）
cargo run                                  # 调试运行
```

测试分布：`api::tests`（格式转换、空文本降级、非法 JSON 参数容错）、
`tools::tests`（schema、bash、glob/grep、文件读写编辑）、
`web::tests`（搜索结果融合、HTML 解析 fixture、重定向识别）。

### 扩展一个工具

1. 在 `src/tools.rs` 的 `TOOL_DEFS` 中加入 `(名称, 描述, 参数列表)`；
2. 实现对应的 `fn xxx(args: &Value) -> Result<String, String>`；
3. 在 `run_tool()` 中增加分发分支；
4. 在 `main.rs` 的 `agent_turn()` 里按需调整展示逻辑（一般无需改动）。

更完整的架构说明、关键数据结构（`Block` / `Message` / `SearchHit`）、依赖用途与
Rust 概念索引（所有权、生命周期、枚举匹配、`OnceLock`、`mpsc` 线程通道等）请见 [Wiki.md](Wiki.md)。

## 常见问题

- **提示 `API Key 环境变量未设置` / 401 错误**：确认配置文件中的 `api_key_env` 对应的环境变量已在当前终端会话中生效。
- **`web_search` 返回网络错误或空结果**：多为网络不可达或搜索引擎页面结构变更，可改用 `web_fetch` 直接抓取已知 URL。
- **命令执行超时**：`bash` 硬超时 30 秒，长任务请拆分为多次调用或放到后台。
- **中文输出乱码（Windows）**：`bash` 工具会尝试用 `encoding_rs` 进行 GBK 解码，若仍异常可先执行 `chcp 65001`。
- **想永久切换模型**：编辑 `~/.haamoney/config.json` 修改 `provider` 或 `model` 字段，或运行时用 `/model` 临时切换。

## 许可证

MIT
