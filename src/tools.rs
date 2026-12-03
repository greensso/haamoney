// ============================================================================
// src/tools.rs — Rust 学习级别逐行注释
// 工具层：定义 AI 可调用的本地工具（read/write/edit/glob/grep/bash/web_search/web_fetch）。
// 适合 Rust 初学者阅读，每一部分都有详细中文注释说明。
// ============================================================================

// 导入 ansi 模块的颜色常量（用于 bash 输出着色）
use crate::ansi::{DIM, RESET};
// 导入 web 模块（用于 web_search、web_fetch 工具）
use crate::web;
// 导入 serde_json 的 json! 宏和 Value 类型（构造和处理 JSON）
use serde_json::{json, Value};
// 导入标准库文件系统模块
use std::fs;
// 导入标准库 IO 相关类型
use std::io::{BufRead, BufReader, Write};
// 导入标准库进程控制模块
use std::process::{Command, Stdio};
// 导入多生产者单消费者通道（用于 bash 命令的实时输出）
use std::sync::mpsc::{self, RecvTimeoutError};
// 导入时间相关类型（用于 bash 超时控制和文件修改时间排序）
use std::time::{Duration, Instant, SystemTime};

// ============================================================================
// 工具定义表
// ============================================================================

// TOOL_DEFS 定义所有可用工具的元数据：名称、描述、参数列表。
// 类型：&[(&str, &str, &[(&str, &str)])] —— 一个切片，每个元素是一个三元组：
//   (工具名, 工具描述, 参数列表)
// 参数列表中的每个元素是 (参数名, 参数类型)，类型后缀 '?' 表示可选。
const TOOL_DEFS: &[(&str, &str, &[(&str, &str)])] = &[
    (
        "read",
        "Read file with line numbers (file path, not directory)",
        &[("path", "string"), ("offset", "number?"), ("limit", "number?")],
    ),
    (
        "write",
        "Write content to file",
        &[("path", "string"), ("content", "string")],
    ),
    (
        "edit",
        "Replace old with new in file (old must be unique unless all=true)",
        &[
            ("path", "string"),
            ("old", "string"),
            ("new", "string"),
            ("all", "boolean?"),
        ],
    ),
    (
        "glob",
        "Find files by pattern, sorted by mtime",
        &[("pat", "string"), ("path", "string?")],
    ),
    (
        "grep",
        "Search files for regex pattern",
        &[("pat", "string"), ("path", "string?")],
    ),
    (
        "web_search",
        "Search the web (DuckDuckGo) for current news, facts, docs; returns title/url/snippet",
        &[("query", "string"), ("max_results", "number?")],
    ),
    (
        "web_fetch",
        "Fetch a URL and return its readable text (truncated)",
        &[("url", "string"), ("max_chars", "number?")],
    ),
    ("bash", "Run shell command", &[("cmd", "string")]),
];

// ============================================================================
// schema() — 生成 OpenAI 函数定义 JSON
// ============================================================================

// schema() 将 TOOL_DEFS 转换为 OpenAI API 期望的工具定义 JSON 数组。
// 返回 Value（serde_json 的通用 JSON 值类型）。
pub fn schema() -> Value {
    // Value::Array 创建一个 JSON 数组
    // TOOL_DEFS.iter() 创建不可变迭代器
    // .map(...) 将每个工具定义转换为 JSON 对象
    // .collect() 收集为 Vec，再包装成 Value::Array
    Value::Array(
        TOOL_DEFS
            .iter()
            .map(|(name, description, params)| {
                // serde_json::Map 是 JSON 对象的有序映射类型
                let mut properties = serde_json::Map::new();
                // required 数组存储必填参数名
                let mut required = Vec::new();

                // 遍历每个参数 (参数名, 类型)
                for (param, ty) in *params {
                    // ty.ends_with('?') 判断类型是否标记为可选
                    let optional = ty.ends_with('?');
                    // trim_end_matches('?') 去掉末尾的 '?' 得到实际类型名
                    let ty = ty.trim_end_matches('?');
                    // 如果类型是 "number"，映射为 JSON Schema 的 "integer"
                    let ty = if ty == "number" { "integer" } else { ty };
                    // 将参数名和类型插入 properties 映射
                    properties.insert((*param).to_string(), json!({ "type": ty }));
                    // 如果不是可选参数，加入 required 数组
                    if !optional {
                        required.push(json!(param));
                    }
                }

                // 构造 OpenAI 函数定义 JSON 对象
                json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": description,
                        "parameters": {
                            "type": "object",
                            "properties": properties,
                            "required": required,
                        }
                    }
                })
            })
            .collect(),
    )
}

// ============================================================================
// schema_anthropic() — 生成 Anthropic 工具定义 JSON
// ============================================================================

// schema_anthropic() 将 TOOL_DEFS 转换为 Anthropic API 期望的工具定义 JSON 数组。
// Anthropic 格式：name, description, input_schema (JSON Schema)
pub fn schema_anthropic() -> Value {
    Value::Array(
        TOOL_DEFS
            .iter()
            .map(|(name, description, params)| {
                let mut properties = serde_json::Map::new();
                let mut required = Vec::new();

                for (param, ty) in *params {
                    let optional = ty.ends_with('?');
                    let ty = ty.trim_end_matches('?');
                    let ty = if ty == "number" { "integer" } else { ty };
                    properties.insert((*param).to_string(), json!({ "type": ty }));
                    if !optional {
                        required.push(json!(param));
                    }
                }

                // Anthropic 格式
                json!({
                    "name": name,
                    "description": description,
                    "input_schema": {
                        "type": "object",
                        "properties": properties,
                        "required": required,
                    }
                })
            })
            .collect(),
    )
}

// ============================================================================
// run_tool() — 工具分发入口
// ============================================================================

// run_tool() 根据工具名分发到对应的处理函数，并统一处理错误。
// 参数：
//   name: &str —— 工具名称
//   args: &Value —— 工具输入参数（JSON）
// 返回值：String —— 工具执行结果或错误信息
pub fn run_tool(name: &str, args: &Value) -> String {
    // match 根据工具名匹配对应的处理函数
    // 每个分支调用相应的函数，返回 Result<String, String>
    let result = match name {
        "read" => read(args),
        "write" => write(args),
        "edit" => edit(args),
        "glob" => glob(args),
        "grep" => grep(args),
        "bash" => bash(args),
        "web_search" => web::web_search(args),
        "web_fetch" => web::web_fetch(args),
        // 默认分支：未知工具返回错误
        _ => Err(format!("unknown tool: {name}")),
    };

    // match 处理结果：Ok 返回输出，Err 返回格式化的错误信息
    match result {
        Ok(output) => output,
        Err(err) => format!("error: {err}"),
    }
}

// ============================================================================
// 参数辅助函数
// ============================================================================

// arg_str() 从 JSON 参数中提取指定键的字符串值。
// 参数带生命周期标注 'a，表示返回的 &str 借用自 args。
fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    // args.get(key) 返回 Option<&Value>
    // .and_then(Value::as_str) 如果是字符串则返回 Some(&str)
    // .ok_or_else(...) 如果 None，返回自定义错误字符串
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing argument: {key}"))
}

// arg_usize() 从 JSON 参数中提取无符号整数，若缺失则返回默认值。
fn arg_usize(args: &Value, key: &str, default: usize) -> usize {
    // args.get(key).and_then(Value::as_u64) 尝试读取 u64
    // unwrap_or(default as u64) 缺失时使用默认值
    // as usize 转换为 usize
    args.get(key).and_then(Value::as_u64).unwrap_or(default as u64) as usize
}

// ============================================================================
// 字节解码辅助函数
// ============================================================================

// decode_bytes() 将字节数组解码为字符串。
// 在 Windows 上尝试 GBK 编码（中文系统兼容），其他平台使用 UTF-8 丢失性解码。
fn decode_bytes(bytes: &[u8]) -> String {
    // std::str::from_utf8 尝试 UTF-8 解码
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(), // 成功则转为拥有所有权的 String
        Err(_) => {
            // 失败时根据平台采用不同策略
            #[cfg(windows)]
            {
                // Windows 上使用 encoding_rs 库的 GBK 解码
                // .0 是解码结果，.into_owned() 转为 String
                encoding_rs::GBK.decode(bytes).0.into_owned()
            }
            #[cfg(not(windows))]
            {
                // 非 Windows 上使用 from_utf8_lossy（非法字符替换为 U+FFFD）
                String::from_utf8_lossy(bytes).into_owned()
            }
        }
    }
}

// ============================================================================
// read 工具
// ============================================================================

// read_text() 读取文件内容并解码为字符串。
fn read_text(path: &str) -> Result<String, String> {
    // fs::read 读取文件全部字节，map_err 将 IO 错误转为字符串错误
    let bytes = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(decode_bytes(&bytes))
}

// read() 工具：读取文件并按行号输出。
fn read(args: &Value) -> Result<String, String> {
    // 提取必填参数 path
    let path = arg_str(args, "path")?;
    // 读取文件并统一换行符（\r\n -> \n, \r -> \n）
    let text = read_text(path)?.replace("\r\n", "\n").replace('\r', "\n");
    // split_inclusive('\n') 按换行符分割，每行保留换行符
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    // 读取 offset 和 limit 参数，分别默认 0 和 行总数
    let offset = arg_usize(args, "offset", 0);
    let limit = arg_usize(args, "limit", lines.len());
    // start 不能超过行数
    let start = offset.min(lines.len());
    // end = start + limit，但不超过行数；saturating_add 防止溢出
    let end = offset.saturating_add(limit).min(lines.len());
    let mut out = String::new();
    // 遍历指定范围的行，带行号输出
    // lines[start..end] 是切片，enumerate 给每行加索引
    for (idx, line) in lines[start..end].iter().enumerate() {
        // {:4} 将行号右对齐占 4 个字符宽度
        out.push_str(&format!("{:4}| {}", offset + idx + 1, line));
    }
    Ok(out)
}

// ============================================================================
// write 工具
// ============================================================================

// write() 工具：将内容写入文件。
fn write(args: &Value) -> Result<String, String> {
    let path = arg_str(args, "path")?;
    let content = arg_str(args, "content")?;
    // fs::write 将内容写入文件（会覆盖已有内容）
    fs::write(path, content).map_err(|e| format!("{path}: {e}"))?;
    Ok("ok".into()) // .into() 将 &str 转为 String
}

// ============================================================================
// edit 工具
// ============================================================================

// edit() 工具：在文件中替换 old 为 new。
fn edit(args: &Value) -> Result<String, String> {
    let path = arg_str(args, "path")?;
    let old = arg_str(args, "old")?;
    let new = arg_str(args, "new")?;
    // 读取可选参数 all，默认 false
    // and_then(Value::as_bool) 尝试读取布尔值，unwrap_or(false) 缺失时默认 false
    let all = args.get("all").and_then(Value::as_bool).unwrap_or(false);
    let text = read_text(path)?;

    // 如果 old 不存在于文本中，返回错误
    if !text.contains(old) {
        return Ok("error: old_string not found".into());
    }

    // 统计 old 出现的次数
    let count = text.matches(old).count();
    // 如果不是 all 模式且 old 出现多次，要求必须唯一
    if !all && count > 1 {
        return Ok(format!(
            "error: old_string appears {count} times, must be unique (use all=true)"
        ));
    }

    // 根据 all 决定替换所有还是只替换第一个
    let replacement = if all {
        text.replace(old, new) // 替换所有
    } else {
        text.replacen(old, new, 1) // 只替换第一个
    };

    // 写回文件
    fs::write(path, replacement).map_err(|e| format!("{path}: {e}"))?;
    Ok("ok".into())
}

// ============================================================================
// glob 工具
// ============================================================================

// glob() 工具：按模式查找文件，按修改时间排序。
fn glob(args: &Value) -> Result<String, String> {
    let pat = arg_str(args, "pat")?;
    // 读取可选参数 path，默认当前目录 "."
    let base = args.get("path").and_then(Value::as_str).unwrap_or(".");
    // 拼接完整模式路径，并去除重复的 //
    let pattern = format!("{base}/{pat}").replace("//", "/");
    // glob::MatchOptions 配置匹配选项
    // require_literal_leading_dot: true 表示隐藏文件（以 . 开头）需要显式匹配
    let opts = glob::MatchOptions {
        require_literal_leading_dot: true,
        ..Default::default() // 其他字段使用默认值（结构体更新语法）
    };
    // glob_with 根据模式和选项查找文件，返回迭代器
    let paths = glob::glob_with(&pattern, opts).map_err(|e| e.to_string())?;
    let mut entries: Vec<(SystemTime, String)> = Vec::new();
    for entry in paths {
        // entry 是 Result，map_err 转换错误
        let path = entry.map_err(|e| e.to_string())?;
        // 获取文件修改时间，如果不是文件或获取失败则用 UNIX_EPOCH
        let mtime = fs::metadata(&path)
            .ok() // 忽略元数据错误
            .filter(|m| m.is_file()) // 只保留普通文件
            .and_then(|m| m.modified().ok()) // 获取修改时间
            .unwrap_or(SystemTime::UNIX_EPOCH); // 默认 Unix 纪元
        entries.push((mtime, path.to_string_lossy().into_owned()));
    }
    // 按修改时间降序排序（最新的在前面）
    // b.0.cmp(&a.0) 反向比较
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    // 提取路径字符串
    let files: Vec<String> = entries.into_iter().map(|(_, p)| p).collect();
    Ok(if files.is_empty() {
        "none".into()
    } else {
        files.join("\n") // 用换行符连接所有路径
    })
}

// ============================================================================
// grep 工具
// ============================================================================

// grep() 工具：在文件中搜索正则模式。
fn grep(args: &Value) -> Result<String, String> {
    let pat = arg_str(args, "pat")?;
    let base = args.get("path").and_then(Value::as_str).unwrap_or(".");
    // 编译正则表达式，编译失败返回错误
    let re = regex::Regex::new(pat).map_err(|e| e.to_string())?;
    let mut hits: Vec<String> = Vec::new();

    // walkdir::WalkDir 递归遍历目录
    // into_iter() 将 WalkDir 转为迭代器
    // filter_map(|e| e.ok()) 过滤掉错误条目
    // 'outer 标记外层循环，用于 break 'outer 提前退出
    'outer: for entry in walkdir::WalkDir::new(base)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        // 只处理普通文件，跳过目录等
        if !entry.file_type().is_file() {
            continue;
        }
        // 读取文件字节，读取失败则跳过
        let Ok(bytes) = fs::read(entry.path()) else {
            continue;
        };
        let text = decode_bytes(&bytes);
        // 按行遍历文件内容
        for (idx, line) in text.lines().enumerate() {
            if re.is_match(line) {
                // 记录匹配行：路径:行号:内容
                hits.push(format!(
                    "{}:{}:{}",
                    entry.path().display(),
                    idx + 1,
                    line.trim_end()
                ));
                // 最多返回 50 个结果，达到后跳出外层循环
                if hits.len() >= 50 {
                    break 'outer;
                }
            }
        }
    }
    Ok(if hits.is_empty() {
        "none".into()
    } else {
        hits.join("\n")
    })
}

// ============================================================================
// bash 工具
// ============================================================================

// bash() 工具：执行 shell 命令并实时捕获输出。
fn bash(args: &Value) -> Result<String, String> {
    let cmd = arg_str(args, "cmd")?;

    // 根据平台选择不同的 shell
    #[cfg(windows)]
    let mut command = {
        let mut c = Command::new("cmd"); // Windows 使用 cmd
        c.args(["/C", cmd]); // /C 表示执行命令后终止
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = Command::new("sh"); // Unix 使用 sh
        c.args(["-c", cmd]); // -c 表示执行命令字符串
        c
    };

    // 将 stdout 和 stderr 都重定向到管道，以便捕获输出
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    // 创建 mpsc 通道，用于线程间传输输出行
    let (tx, rx) = mpsc::channel::<Vec<u8>>();

    // 为 stdout 和 stderr 各启动一个读取线程
    for stream in [
        child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let tx = tx.clone(); // 克隆发送端给每个线程
        // std::thread::spawn 启动新线程
        // move 关键字将 tx 的所有权移入闭包
        std::thread::spawn(move || {
            // BufReader 按行读取，split(b'\n') 按换行符分割
            for line in BufReader::new(stream).split(b'\n') {
                match line {
                    Ok(line) => {
                        // 发送读取到的行，如果通道已关闭则退出
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
    }

    // 丢弃主线程的 tx 副本，当所有子线程结束后 rx 会变为 Disconnected
    drop(tx);

    // 设置 30 秒超时截止时间
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut output = String::new();
    let mut timed_out = false;

    // 循环接收输出行，直到超时或通道断开
    loop {
        // 计算剩余时间
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            timed_out = true;
            break;
        }
        // recv_timeout 在指定时间内等待消息
        match rx.recv_timeout(remaining) {
            Ok(line) => {
                let text = decode_bytes(&line);
                let text = text.trim_end_matches(['\r', '\n']); // 去除行尾换行
                // 实时打印输出行（暗色前缀 │）
                println!("  {DIM}│ {text}{RESET}");
                let _ = std::io::stdout().flush();
                output.push_str(text);
                output.push('\n');
            }
            Err(RecvTimeoutError::Timeout) => {
                timed_out = true;
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break, // 所有线程结束
        }
    }

    // 如果超时，杀死子进程
    if timed_out {
        let _ = child.kill();
        output.push_str("\n(timed out after 30s)");
    }
    // 等待子进程退出
    let _ = child.wait();

    let trimmed = output.trim();
    Ok(if trimmed.is_empty() {
        "(empty)".into()
    } else {
        trimmed.to_string()
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // tmpfile() 在系统临时目录创建测试文件路径
    fn tmpfile(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("haamoney-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    }

    // 测试：写入后读取，验证行号
    #[test]
    fn write_then_read_with_line_numbers() {
        let path = tmpfile("read.txt");
        assert_eq!(
            run_tool("write", &json!({"path": path, "content": "alpha\nbeta\ngamma\n"})),
            "ok"
        );
        let out = run_tool("read", &json!({"path": path, "offset": 1, "limit": 1}));
        assert_eq!(out, "   2| beta\n");
        let full = run_tool("read", &json!({"path": path}));
        assert_eq!(full, "   1| alpha\n   2| beta\n   3| gamma\n");
    }

    // 测试：edit 要求 old 字符串唯一
    #[test]
    fn edit_requires_unique_match() {
        let path = tmpfile("edit.txt");
        fs::write(&path, "x x y").unwrap();
        let out = run_tool("edit", &json!({"path": path, "old": "x", "new": "z"}));
        assert!(out.contains("appears 2 times"));
        let out = run_tool("edit", &json!({"path": path, "old": "x", "new": "z", "all": true}));
        assert_eq!(out, "ok");
        assert_eq!(fs::read_to_string(&path).unwrap(), "z z y");
        let out = run_tool("edit", &json!({"path": path, "old": "nope", "new": "z"}));
        assert_eq!(out, "error: old_string not found");
    }

    // 测试：glob 和 grep
    #[test]
    fn glob_and_grep() {
        let dir = std::env::temp_dir().join(format!("haamoney-test-{}-gg", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.rs"), "fn main() {}\n").unwrap();
        fs::write(dir.join("b.txt"), "nothing\n").unwrap();
        let base = dir.to_string_lossy().replace('\\', "/");
        let out = run_tool("glob", &json!({"pat": "*.rs", "path": base}));
        assert!(out.contains("a.rs"));
        assert!(!out.contains("b.txt"));
        let out = run_tool("grep", &json!({"pat": "fn main", "path": base}));
        assert!(out.contains("a.rs:1:fn main() {}"));
        let out = run_tool("grep", &json!({"pat": "zzz_missing", "path": base}));
        assert_eq!(out, "none");
    }

    // 测试：bash 执行命令并捕获输出
    #[test]
    fn bash_runs_and_captures_output() {
        let out = run_tool("bash", &json!({"cmd": "echo hello_haamoney"}));
        assert!(out.contains("hello_haamoney"));
        let out = run_tool("bash", &json!({"cmd": "exit 0"}));
        assert_eq!(out, "(empty)");
    }

    // 测试：schema 格式与 Python 端兼容
    #[test]
    fn schema_matches_python_format() {
        let schema = schema();
        let tools = schema.as_array().unwrap();
        assert_eq!(tools.len(), 8);
        let read = &tools[0]["function"];
        assert_eq!(read["name"], "read");
        assert_eq!(read["parameters"]["required"], json!(["path"]));
        assert_eq!(read["parameters"]["properties"]["offset"]["type"], "integer");
        assert_eq!(read["parameters"]["properties"]["path"]["type"], "string");
    }
}
