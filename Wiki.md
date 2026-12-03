# haamoney 项目 Wiki

本 wiki 记录 haamoney 项目的架构、模块职责、关键数据结构、开发指南及 Rust 学习要点。

---

## 1. 项目概览

`haamoney` 是一个基于 Rust 编写的命令行 AI 编程助手。它通过大模型 API（支持 OpenAI 兼容格式与 Anthropic 格式）进行对话，支持工具调用（函数调用），可在终端中与 AI 协作编写代码、执行 shell 命令、搜索网页等。

- **包名**: `haamoney`
- **版本**: `0.1.0`
- **Rust Edition**: `2021`
- **入口点**: `src/main.rs`
- **构建方式**: `cargo build` / `cargo run`

---

## 2. 目录结构

```
haamoney/
├── Cargo.toml          # 项目清单与依赖
├── Cargo.lock          # 锁定的依赖版本
├── src/
│   ├── main.rs         # 程序入口：REPL 循环、对话管理、终端渲染、3D Logo、/model 命令
│   ├── api.rs          # API 层：构造请求、发送 HTTP、解析响应（OpenAI/Anthropic 双格式）
│   ├── config.rs       # 配置层：~/.haamoney/config.json 读取、ProviderConfig、ApiType
│   ├── tools.rs        # 工具层：定义可调用工具（bash、glob、grep、edit、write、read 等）
│   ├── web.rs          # Web 层：网页搜索、抓取、HTML 清洗、重定向处理
│   └── ansi.rs         # ANSI 颜色常量：终端输出着色
├── tests/              # 集成测试（如有）
├── target/             # 构建产出（建议 gitignore 忽略）
├── Wiki.md             # 本文件
```

---

## 3. 模块职责（src/ 下所有 .rs 文件）

### 3.1 `src/main.rs` — 程序入口与 REPL

负责程序的主循环：

1. 加载配置文件 `~/.haamoney/config.json`，解析供应商、模型、API 类型等。
2. 从环境变量读取 API Key（变量名由配置文件指定）。
3. 打印 3D 字符 Logo、欢迎语、系统信息面板（版本、OS、架构、供应商、API 类型、模型、API 地址、API Key 环境变量、工作目录）。
4. 进入 REPL 循环：
   - 显示分隔符和提示符 `❯`。
   - 读取用户输入（`stdin`）。
   - 处理特殊命令：`/q` 或 `exit` 退出；`/c` 清空对话历史；`/model` 切换供应商/模型。
   - 将用户输入封装为 `Message::User`，推入对话历史。
   - 调用 `api::call_api` 获取 AI 回复（传递 model、base_url、api_key、api_type）。
   - 对回复中的 `Block::Text` 打印彩色文本；对 `Block::ToolUse` 执行工具并将结果推回对话。
   - 如果没有工具调用，结束本轮对话；否则继续下一轮（支持多轮工具调用）。

关键函数：
- `separator()` — 生成终端宽度的分隔线。
- `render_markdown()` — 简单的 Markdown 渲染（目前仅处理 `**粗体**`）。
- `capitalize()` — 首字母大写。
- `first_arg_preview()` / `result_preview()` — 工具调用参数和结果的预览截断。
- `agent_turn()` — 单轮 AI 对话与工具执行的核心循环。
- `print_logo()` — 打印 3D 立体彩色 HAAMONEY Logo。
- `main()` — 程序入口。

本文件已包含完整的 Rust 学习级别逐行中文注释。

### 3.2 `src/config.rs` — 配置层

负责配置文件的读取与解析：

- **`ApiType` 枚举**：API 类型，支持 `OpenAI`（OpenAI 兼容格式）和 `Anthropic`（Anthropic 格式）。
- **`ProviderConfig` 结构体**：单个供应商配置，包含 `name`、`api_type`、`base_url`、`api_key_env`、`default_model`。
- **`AppConfig` 结构体**：应用整体配置，包含 `provider`（当前供应商）、`providers`（供应商列表）、`model`（可选覆盖模型）、`temperature`、`max_tokens`、`api_type`（可选全局覆盖）。
- **`config_path()`**：确定配置文件路径，优先级：当前目录 `haamoney.json` > 用户主目录 `~/.haamoney/config.json`。
- **`load_config()`**：读取配置文件，不存在则创建默认配置（含 DeepSeek、NVIDIA、Anthropic 示例）。
- **`get_current_model()` / `get_base_url()` / `get_api_key_env()` / `get_api_type()`**：从配置获取当前使用的模型名、API 地址、API Key 环境变量名、API 类型。

本文件已包含完整的 Rust 学习级别逐行中文注释。

### 3.3 `src/api.rs` — API 通信层

负责与大模型 API 交互，支持 OpenAI 兼容格式与 Anthropic 格式双格式：

- **`Block` 枚举**：AI 回复的内容块，可以是 `Text(String)` 或 `ToolUse { id, name, input }`。
- **`Message` 枚举**：对话历史中的一条消息，可以是 `User(String)`、`Assistant(Vec<Block>)` 或 `ToolResults(Vec<(String, String)>)`。
- **`to_openai_messages()`**：将内部 `Message` 格式转换为 OpenAI/DeepSeek API 期望的 JSON 数组。
- **`to_anthropic_messages()`**：将内部 `Message` 格式转换为 Anthropic API 期望的格式（system 单独字段，content 为数组）。
- **`from_openai_response()`**：从 OpenAI 格式 API 返回的 JSON 中解析出 `Block` 向量。
- **`from_anthropic_response()`**：从 Anthropic 格式 API 返回的 JSON 中解析出 `Block` 向量。
- **`extract_system_and_messages()`**：提取 system prompt 与 messages，供 Anthropic 格式使用。
- **`call_api()`**：公开函数，根据 `api_type` 构造不同格式的请求，发送 HTTP 请求，解析响应并返回 `Vec<Block>`。

本文件已包含完整的 Rust 学习级别逐行中文注释。

### 3.4 `src/tools.rs` — 工具层

定义 AI 可调用的本地工具，包括：

| 工具名 | 功能 |
|--------|------|
| `read` | 读取文件并带行号输出，支持 offset/limit 分页 |
| `write` | 将内容写入文件（覆盖） |
| `edit` | 在文件中替换字符串，支持 `all=true` 替换所有 |
| `glob` | 按模式查找文件，按修改时间排序 |
| `grep` | 在文件中搜索正则模式，最多返回 50 个结果 |
| `bash` | 执行 shell 命令，实时捕获 stdout/stderr，30 秒超时 |
| `web_search` | 搜索网页（360/必应/DuckDuckGo），返回标题/URL/摘要 |
| `web_fetch` | 抓取网页并提取可读文本，支持重定向跟随 |

关键函数：
- `schema()` — 生成 OpenAI 函数定义 JSON 数组。
- `schema_anthropic()` — 生成 Anthropic 工具定义 JSON 数组（input_schema 格式）。
- `run_tool()` — 根据工具名分发到对应处理函数，统一错误处理。
- `read()` / `write()` / `edit()` / `glob()` / `grep()` / `bash()` — 各工具具体实现。

本文件已包含完整的 Rust 学习级别逐行中文注释。

### 3.5 `src/web.rs` — Web 层

提供网页搜索和抓取能力：

- **搜索引擎**：360 搜索、必应（多端点备用）、DuckDuckGo（POST 表单）。
- **RRF 算法**：Reciprocal Rank Fusion 融合多个引擎结果，去重并按相关性排序。
- **HTML 解析**：使用 `scraper` 库解析搜索结果页面，提取标题、URL、摘要。
- **URL 清理**：处理相对 URL、协议相对 URL（`//` 开头）、搜索引擎重定向链接。
- **网页抓取**：`web_fetch` 抓取页面，提取可见文本（跳过 script/style 等），跟随最多 3 次重定向，支持字符截断。
- **重定向检测**：支持 `<meta http-equiv="refresh">` 和 JavaScript `location.replace/assign`。

关键函数：
- `http_get()` — 发送 HTTP GET/POST 请求。
- `parse_so()` / `parse_bing()` / `parse_ddg()` — 各搜索引擎 HTML 解析。
- `merge_results()` — RRF 结果融合。
- `html_to_text()` — HTML 转纯文本。
- `find_redirect()` — 检测页面重定向。
- `web_search()` / `web_fetch()` — 公开工具函数。

本文件已包含完整的 Rust 学习级别逐行中文注释。

### 3.5 `src/ansi.rs` — ANSI 颜色常量

定义终端 ANSI 转义码常量，用于彩色输出：

| 常量 | 值 | 含义 |
|------|-----|------|
| `RESET` | `\x1b[0m` | 重置所有颜色和样式 |
| `BOLD` | `\x1b[1m` | 加粗 |
| `DIM` | `\x1b[2m` | 暗色 |
| `BLUE` | `\x1b[34m` | 蓝色 |
| `CYAN` | `\x1b[36m` | 青色 |
| `GREEN` | `\x1b[32m` | 绿色 |
| `RED` | `\x1b[31m` | 红色 |

本文件已包含完整的 Rust 学习级别逐行中文注释。

---

## 4. 关键数据结构

### 4.1 `Block`（定义在 `src/api.rs`）

```rust
pub enum Block {
    Text(String),
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
}
```

- `Text`：助手回复的纯文本。
- `ToolUse`：助手请求调用的工具，包含调用 ID、工具名和 JSON 输入参数。

### 4.2 `Message`（定义在 `src/api.rs`）

```rust
pub enum Message {
    User(String),
    Assistant(Vec<Block>),
    ToolResults(Vec<(String, String)>),
}
```

- `User`：用户输入的文本。
- `Assistant`：助手回复，包含多个内容块。
- `ToolResults`：工具执行后的返回结果，每个元素为 `(工具调用 ID, 结果文本)`。

### 4.3 `SearchHit`（定义在 `src/web.rs`）

```rust
struct SearchHit {
    title: String,
    url: String,
    snippet: String,
}
```

表示一条搜索结果，包含标题、URL 和摘要。

### 4.4 `Value` (serde_json)

`serde_json::Value` 是 Rust 中表示任意 JSON 数据的类型，可表示对象、数组、字符串、数字、布尔值和空值。在本项目中广泛用于构造和解析 API 请求/响应。

---

## 5. 依赖说明（Cargo.toml）

| crate | 用途 |
|-------|------|
| `serde` / `serde_json` | JSON 序列化/反序列化（启用 `preserve_order`、`derive`） |
| `reqwest` | HTTP 客户端（启用 `blocking`, `gzip`, `json`） |
| `chrono` | 日期时间处理（系统提示词中的当前日期） |
| `regex` | 正则表达式（Markdown 渲染、HTML 清洗、重定向检测） |
| `terminal_size` | 获取终端宽度用于分隔线 |
| `scraper` | HTML 解析（Web 层搜索结果解析） |
| `html-escape` | HTML 实体解码（URL 重定向清理） |
| `encoding_rs` | 字符编码转换（Windows 上 GBK 解码） |
| `url` | URL 解析和拼接 |
| `walkdir` | 递归目录遍历（grep 工具） |
| `glob` | 文件 glob 模式匹配 |
| `ego-tree` | HTML DOM 树处理（scraper 底层依赖） |
| `dirs` | 跨平台获取用户配置/主目录路径 |

---

## 6. 开发指南

### 6.1 构建

```bash
cargo build
```

### 6.2 运行

```bash
cargo run
```

首次运行会在 `~/.haamoney/config.json` 创建默认配置。编辑该文件，确认供应商列表与 `api_key_env` 字段，然后在终端设置对应的环境变量：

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

也可直接修改配置文件中的 `provider` 字段切换默认供应商，或运行时用 `/model` 命令临时切换。

### 6.3 测试

```bash
cargo test
```

当前共有 15 个单元测试，全部通过。测试涵盖：

- `api::tests` — 对话格式转换（OpenAI/Anthropic）、空文本降级、非法 JSON 参数容错。
- `tools::tests` — 工具 schema 格式（OpenAI/Anthropic）、bash 执行、glob/grep、文件读写编辑。
- `web::tests` — 搜索结果融合、HTML 解析、重定向处理。

### 6.4 代码风格

- 使用 `cargo fmt` 格式化代码。
- 使用 `cargo clippy` 进行 lint 检查。
- 公开项（`pub`）应有文档注释；内部项建议添加行内注释说明非显而易见的逻辑。
- 所有 `src/` 下的 `.rs` 文件均已添加 Rust 学习级别的逐行中文注释。

---

## 7. Rust 学习要点（针对本项目）

本项目适合 Rust 初学者学习以下核心概念：

| 概念 | 在本项目中的体现 | 所在文件 |
|------|----------------|----------|
| **所有权与借用** | `&str`、`&[Message]`、`&Value` 等引用类型；`String` 与 `&str` 的转换（`.to_string()`） | 全部文件 |
| **枚举与模式匹配** | `Block`、`Message` 枚举；`match` 穷举所有变体；`if let` / `let ... else` 简写 | `api.rs`, `main.rs` |
| **错误处理** | `Result<T, E>`；`?` 运算符提前返回错误；`unwrap_or_default()`、`unwrap_or_else()` 提供默认值 | 全部文件 |
| **Option 类型** | `.get("key")` 返回 `Option<&Value>`；`.and_then()` 链式调用 | `api.rs`, `tools.rs`, `web.rs` |
| **Vec 与迭代器** | `Vec<T>` 动态数组；`.iter()`、`.map()`、`.collect()` | 全部文件 |
| **宏** | `json!` 构造 JSON；`vec!` 创建向量；`format!` 格式化字符串；`include_str!` 嵌入文件 | 全部文件 |
| **Trait** | `Into`（`.into()`）；`Display`（`format!`）；`Serialize`/`Deserialize`（serde_json） | 全部文件 |
| **模块系统** | `mod` 定义模块；`pub` 控制可见性；`crate::` 路径；`use super::*` 导入父模块 | `main.rs`, `tools.rs` |
| **条件编译** | `#[cfg(test)]` 仅在测试时编译；`#[cfg(windows)]` / `#[cfg(not(windows))]` 平台特定代码 | `tools.rs`, `web.rs` |
| **生命周期** | `fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String>` | `tools.rs` |
| **闭包与迭代器** | `.map(\|...\| ...)`、`.filter_map()`、`.and_then()` | 全部文件 |
| **结构体更新语法** | `..Default::default()` 填充剩余字段 | `tools.rs`, `web.rs` |
| **OnceLock** | 线程安全的单例，用于正则表达式只编译一次 | `web.rs` |
| **多线程与通道** | `std::thread::spawn`、`mpsc` 通道（bash 工具实时输出） | `tools.rs` |
| **原始字符串** | `r#"..."#` 用于包含双引号和反斜杠的字符串 | `web.rs` |

---

## 8. 常见问题

**Q: 运行时报错 "DEEPSEEK_API_KEY 未设置"?**  
A: 请在运行前设置环境变量 `DEEPSEEK_API_KEY` 为你的 DeepSeek API 密钥。

**Q: 如何添加新工具?**  
A: 在 `src/tools.rs` 中实现工具函数，在 `TOOL_DEFS` 中注册元数据，并在 `schema()` 和 `run_tool()` 中添加对应分支，然后在 `main.rs` 的 `agent_turn` 中处理新的工具名即可。

**Q: 如何修改系统提示词?**  
A: 编辑 `src/main.rs` 中 `main()` 函数里的 `system_prompt` 字符串构造部分。

**Q: 测试失败怎么办?**  
A: 运行 `cargo test` 查看具体失败信息；大多数测试不依赖网络，应在本地即可通过。

**Q: web_search 返回 "network blocked"?**  
A: 可能是网络无法访问搜索引擎，或搜索引擎页面结构已变更。可尝试使用 `web_fetch` 直接抓取已知 URL。

---

## 9. 许可证

本项目采用 MIT 许可证（或项目实际使用的许可证）。

---

*Wiki 最后更新：2026-12-03*

