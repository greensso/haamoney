// ============================================================================
// src/api.rs — Rust 学习级别逐行注释
// 本文件负责与大模型 API 通信：构造请求、发送 HTTP、解析响应。
// 支持 OpenAI 兼容格式和 Anthropic 格式。
// 适合 Rust 初学者阅读，每一行都有详细中文注释说明。
// ============================================================================

use serde_json::{json, Value};

// 定义 Block 枚举，表示 AI 回复中的一个内容块。
// 枚举（enum）是 Rust 的代数数据类型，一个变量可以是多种形态之一。
//
// Block::Text(String) —— 纯文本块，包含一个 String（堆分配的可变字符串）
// Block::ToolUse —— 工具调用块，包含三个字段：
//   id: 工具调用的唯一标识符
//   name: 工具名称（如 web_search、bash 等）
//   input: 传给工具的输入参数，类型为 Value（任意 JSON）
//
// 注意：这里使用了具名字段风格的枚举变体，类似于结构体。
pub enum Block {
    Text(String),
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
}

// 定义 Message 枚举，表示对话历史中的一条消息。
//
// Message::User(String) —— 用户发送的文本消息
// Message::Assistant(Vec<Block>) —— 助手回复，包含多个 Block（文本 + 工具调用）
// Message::ToolResults(Vec<(String, String)>) —— 工具执行结果，是一个元组向量，
//   每个元素是 (工具调用 id, 工具返回的文本结果)
//
// Vec<T> 是 Rust 的动态数组（可变长度），存储在堆上。
// (String, String) 是元组（tuple），两个 String 组成的固定大小组合。
pub enum Message {
    User(String),
    Assistant(Vec<Block>),
    ToolResults(Vec<(String, String)>),
}

// 函数 to_openai_messages：将内部 Message 格式转换为 OpenAI/DeepSeek API 期望的 JSON 格式。
//
// 参数：
//   messages: &[Message] —— 消息切片，&[T] 表示借用的 T 数组片段，不拥有所有权
//   system_prompt: &str —— 系统提示词字符串切片
//
// 返回值：
//   Vec<Value> —— 一个 JSON 值的动态数组，每个元素是一条 API 消息
//
// fn 关键字定义函数。没有 pub 表示这是私有函数，只在本模块内可见。
fn to_openai_messages(messages: &[Message], system_prompt: &str) -> Vec<Value> {
    // json! 宏构造一个 JSON 对象：{"role": "system", "content": system_prompt}
    // vec![...] 宏创建一个包含单个元素的 Vec，作为输出向量的初始值。
    // mut 关键字表示该变量是可变的（Rust 默认变量不可变）。
    let mut out = vec![json!({ "role": "system", "content": system_prompt })];
    // for msg in messages 遍历消息切片。
    // 因为 messages 是 &[Message]，这里会自动解引用，msg 的类型是 &Message。
    for msg in messages {
        // match 是 Rust 的模式匹配，必须穷举所有情况（穷举性检查）。
        match msg {
            // 匹配用户消息，将其转换为 {"role": "user", "content": text}
            Message::User(text) => out.push(json!({ "role": "user", "content": text })),
            // 匹配助手消息，需要处理文本和工具调用两部分
            Message::Assistant(blocks) => {
                // 创建两个可变容器：文本字符串和工具调用向量
                let mut text = String::new();           // 空字符串，用于拼接所有文本块
                let mut tool_calls = Vec::new();        // 空向量，用于收集所有工具调用

                // 遍历助手消息中的每个 Block
                for block in blocks {
                    match block {
                        // 文本块：追加到 text 字符串
                        // push_str 将字符串切片追加到 String，不获取所有权
                        Block::Text(t) => text.push_str(t),

                        // 工具调用块：构造 OpenAI 格式的 tool_calls 条目
                        Block::ToolUse { id, name, input } => tool_calls.push(json!({
                            "id": id,                                    // 工具调用 ID
                            "type": "function",                          // 固定值，表示函数调用
                            "function": {
                                "name": name,                            // 工具名称
                                // serde_json::to_string 将 Value 序列化为 JSON 字符串
                                // unwrap_or_default() 如果序列化失败则返回空字符串
                                "arguments": serde_json::to_string(input).unwrap_or_default(),
                            }
                        })),
                    }
                }

                // 如果文本为空，content 设为 JSON 空值（Null）；否则设为文本字符串
                // if-else 是表达式，返回其中一个分支的值
                let content = if text.is_empty() {
                    Value::Null
                } else {
                    Value::String(text)
                };

                // 构造助手消息 JSON 对象
                let mut msg = json!({ "role": "assistant", "content": content });

                // 如果有工具调用，将 tool_calls 数组添加到消息中
                // msg["tool_calls"] 使用索引语法修改 JSON 对象（需要 Value 支持索引）
                if !tool_calls.is_empty() {
                    msg["tool_calls"] = Value::Array(tool_calls);
                }

                // 将构造好的消息推入输出向量
                out.push(msg);
            }

            // 匹配工具结果消息：每个 (id, content) 对生成一条 role 为 "tool" 的消息
            Message::ToolResults(results) => {
                for (id, content) in results {
                    // 解构元组：id 是第一个 String，content 是第二个 String
                    out.push(json!({
                        "role": "tool",
                        "tool_call_id": id,
                        "content": content,
                    }));
                }
            }
        }
    }
    out // 函数最后一行表达式作为返回值，不需要分号，也不需要 return 关键字
}

// 函数 to_anthropic_messages：将内部 Message 格式转换为 Anthropic API 期望的 JSON 格式。
//
// 参数：
//   messages: &[Message] —— 消息切片
//   system_prompt: &str —— 系统提示词字符串切片
//
// 返回值：
//   (String, Vec<Value>) —— (system 字符串, messages 数组)
fn to_anthropic_messages(messages: &[Message], system_prompt: &str) -> (String, Vec<Value>) {
    let mut system = system_prompt.to_string();
    let mut msgs = Vec::new();

    for msg in messages {
        match msg {
            Message::User(text) => {
                msgs.push(json!({ "role": "user", "content": text }));
            }
            Message::Assistant(blocks) => {
                let mut content = Vec::new();
                for block in blocks {
                    match block {
                        Block::Text(t) => {
                            if !t.is_empty() {
                                content.push(json!({ "type": "text", "text": t }));
                            }
                        }
                        Block::ToolUse { id, name, input } => {
                            content.push(json!({
                                "type": "tool_use",
                                "id": id,
                                "name": name,
                                "input": input,
                            }));
                        }
                    }
                }
                if !content.is_empty() {
                    msgs.push(json!({ "role": "assistant", "content": content }));
                }
            }
            Message::ToolResults(results) => {
                let mut content = Vec::new();
                for (id, result) in results {
                    content.push(json!({
                        "type": "tool_result",
                        "tool_use_id": id,
                        "content": result,
                    }));
                }
                if !content.is_empty() {
                    msgs.push(json!({ "role": "user", "content": content }));
                }
            }
        }
    }

    (system, msgs)
}

// 函数 from_openai_response：从 OpenAI 格式 API 返回的 JSON 中解析出 Block 向量。
//
// 参数：
//   data: &Value —— API 返回的完整 JSON 值的引用
//
// 返回值：
//   Result<Vec<Block>, String> —— Rust 的错误处理类型：
//     Ok(Vec<Block>) 表示成功，包含解析出的块列表
//     Err(String) 表示失败，包含错误信息字符串
//
// Result<T, E> 是 Rust 的核心错误处理机制，强制调用者处理错误可能性。
fn from_openai_response(data: &Value) -> Result<Vec<Block>, String> {
    // 使用 JSON Pointer (/choices/0/message) 定位到响应中的第一条消息
    // .pointer() 返回 Option<&Value>，如果路径不存在则返回 None
    // .ok_or(...) 将 Option 转换为 Result，None 时提供错误信息
    // ? 运算符：如果是 Err，提前返回并携带错误；如果是 Ok，解包继续执行
    let msg = data
        .pointer("/choices/0/message")
        .ok_or("unexpected API response: no choices")?;

    // 创建一个可变的 Block 向量，用于收集解析出的块
    let mut blocks = Vec::new();

    // 尝试获取 content 字段并将其作为字符串读取
    // .get("content") 返回 Option<&Value>
    // .and_then(Value::as_str) 如果是 Some 且能转为 &str 则返回 Some(&str)，否则 None
    // if let Some(...) = ... 是模式匹配的简写，只处理 Some 情况
    if let Some(content) = msg.get("content").and_then(Value::as_str) {
        // 如果 content 非空，创建一个文本块并推入
        // .to_string() 将 &str 转换为拥有所有权的 String
        if !content.is_empty() {
            blocks.push(Block::Text(content.to_string()));
        }
    }

    // 尝试获取 tool_calls 数组
    if let Some(tool_calls) = msg.get("tool_calls").and_then(Value::as_array) {
        // 遍历每个工具调用对象
        for tc in tool_calls {
            // 获取 id 字段，必须存在且为字符串，否则返回错误
            let id = tc
                .get("id")
                .and_then(Value::as_str)
                .ok_or("unexpected API response: tool call without id")?;

            // 获取 function 对象，必须存在
            let function = tc
                .get("function")
                .ok_or("unexpected API response: tool call without function")?;

            // 获取 name 字段，必须存在且为字符串
            let name = function
                .get("name")
                .and_then(Value::as_str)
                .ok_or("unexpected API response: tool call without name")?;

            // 获取 arguments 字段（JSON 字符串），尝试反序列化为 Value
            // 如果解析失败，使用空对象 json!({}) 作为默认值
            let input = function
                .get("arguments")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_else(|| json!({}));

            // 构造 ToolUse 块并推入
            // id.to_string() 将 &str 转为 String（因为结构体字段需要拥有所有权）
            blocks.push(Block::ToolUse {
                id: id.to_string(),
                name: name.to_string(),
                input,
            });
        }
    }

    // 返回 Ok 包装的块向量
    Ok(blocks)
}

// 函数 from_anthropic_response：从 Anthropic 格式 API 返回的 JSON 中解析出 Block 向量。
//
// 参数：
// 函数 from_anthropic_response：从 Anthropic 格式 API 返回的 JSON 中解析出 Block 向量。
//
// 参数：
//   data: &Value —— API 返回的完整 JSON 值的引用
//
// 返回值：
//   Result<Vec<Block>, String> —— Rust 的错误处理类型：
//     Ok(Vec<Block>) 表示成功，包含解析出的块列表
//     Err(String) 表示失败，包含错误信息字符串
//
// Anthropic 响应格式示例：
// {
//   "content": [
//     {"type": "text", "text": "Hello"},
//     {"type": "tool_use", "id": "toolu_123", "name": "bash", "input": {"cmd": "ls"}}
//   ]
// }
fn from_anthropic_response(data: &Value) -> Result<Vec<Block>, String> {
    // 创建一个可变的 Block 向量，用于收集解析出的块
    let mut blocks = Vec::new();

    // Anthropic 响应格式：content 是数组，包含 text 和 tool_use 对象
    // .get("content") 获取 content 字段
    // .and_then(Value::as_array) 如果是数组则返回 Some(&Vec<Value>)，否则 None
    if let Some(content) = data.get("content").and_then(Value::as_array) {
        // 遍历 content 数组中的每个元素
        for item in content {
            // 获取 type 字段，判断是 text 还是 tool_use
            if let Some(item_type) = item.get("type").and_then(Value::as_str) {
                match item_type {
                    // 文本块：提取 text 字段
                    "text" => {
                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                // .to_string() 将 &str 转换为拥有所有权的 String
                                blocks.push(Block::Text(text.to_string()));
                            }
                        }
                    }
                    // 工具调用块：提取 id、name、input 字段
                    "tool_use" => {
                        // 获取 id 字段，必须存在且为字符串，否则返回错误
                        let id = item
                            .get("id")
                            .and_then(Value::as_str)
                            .ok_or("unexpected API response: tool_use without id")?;

                        // 获取 name 字段，必须存在且为字符串
                        let name = item
                            .get("name")
                            .and_then(Value::as_str)
                            .ok_or("unexpected API response: tool_use without name")?;

                        // 获取 input 字段（JSON 对象），如果不存在则使用空对象
                        // .cloned() 克隆 Value（因为需要拥有所有权）
                        let input = item
                            .get("input")
                            .cloned()
                            .unwrap_or_else(|| json!({}));

                        // 构造 ToolUse 块并推入
                        blocks.push(Block::ToolUse {
                            id: id.to_string(),
                            name: name.to_string(),
                            input,
                        });
                    }
                    // 忽略未知类型（如 thinking 等）
                    _ => {}
                }
            }
        }
    }

    // 返回 Ok 包装的块向量
    Ok(blocks)
}

// 函数 extract_system_and_messages：从消息历史中提取 system prompt 和 messages。
// Anthropic 格式要求 system 单独传递，messages 中不包含 system 角色。
//
// 参数：
//   messages: &[Message] —— 消息切片
//   system_prompt: &str —— 系统提示词字符串切片
//
// 返回值：
//   (String, Vec<Value>) —— (system 字符串, messages 数组)
//
// 该函数是 to_anthropic_messages 的简单封装，语义上更清晰：
// 明确表示"提取 system 和 messages"，而非"转换为 Anthropic 格式"。
fn extract_system_and_messages(messages: &[Message], system_prompt: &str) -> (String, Vec<Value>) {
    let (system, msgs) = to_anthropic_messages(messages, system_prompt);
    (system, msgs)
}

// 函数 call_api：向 API 发送聊天请求并返回解析后的 Block 列表。
//
// 参数：
//   messages: &[Message] —— 对话历史
//   system_prompt: &str —— 系统提示词
//   model: &str —— 模型名称
//   base_url: &str —— API 基础 URL
//   api_key: &str —— API Key
//   api_type: crate::config::ApiType —— API 类型
//
// 返回值：
//   Result<Vec<Block>, String> —— 成功返回助手回复的块，失败返回错误信息
pub fn call_api(
    messages: &[Message],
    system_prompt: &str,
    model: &str,
    base_url: &str,
    api_key: &str,
    api_type: crate::config::ApiType,
) -> Result<Vec<Block>, String> {
    let (api_url, payload, auth_header) = match api_type {
        crate::config::ApiType::OpenAI => {
            let api_url = format!("{base_url}/chat/completions");
            let payload = json!({
                "model": model,
                "max_tokens": 8192,
                "messages": to_openai_messages(messages, system_prompt),
                "tools": crate::tools::schema(),
            });
            let auth_header = format!("Bearer {api_key}");
            (api_url, payload, auth_header)
        }
        crate::config::ApiType::Anthropic => {
            let api_url = format!("{base_url}/v1/messages");
            // Anthropic 格式：system 单独字段，tools 在顶层
            let (system, msgs) = extract_system_and_messages(messages, system_prompt);
            let payload = json!({
                "model": model,
                "max_tokens": 8192,
                "system": system,
                "messages": msgs,
                "tools": crate::tools::schema_anthropic(),
            });
            let auth_header = format!("Bearer {api_key}");
            (api_url, payload, auth_header)
        }
    };

    let response = reqwest::blocking::Client::new()
        .post(&api_url)
        .header("Authorization", auth_header)
        .header("Content-Type", "application/json")
        .json(&payload)
        .send()
        .map_err(|e| e.to_string())?;
    // 获取 HTTP 状态码
    let status = response.status();

    // 读取响应体为文本字符串
    // .text() 返回 Result<String, Error>
    let body = response.text().map_err(|e| e.to_string())?;

    // 如果状态码不是成功（2xx），返回错误
    if !status.is_success() {
        return Err(format!("HTTP {status}: {body}"));
    }

    // 将响应体字符串解析为 serde_json::Value
    let data: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;

    // 根据 API 类型解析响应
    match api_type {
        crate::config::ApiType::OpenAI => from_openai_response(&data),
        crate::config::ApiType::Anthropic => from_anthropic_response(&data),
    }
}
// ============================================================================
// 单元测试模块
// #[cfg(test)] 表示仅在运行 cargo test 时编译此模块
// mod tests 定义一个名为 tests 的子模块
// use super::* 导入父模块的所有公开项（Block、Message、to_openai_messages 等）
// ============================================================================
#[cfg(test)]
mod tests {
    use super::*;

    // 测试 1：验证对话历史转换为 OpenAI 格式的正确性
    #[test]
    fn converts_history_to_openai_format() {
        // 构造测试数据：用户说 "hi"，助手回复文本 "searching" 并调用 web_search 工具，
        // 然后返回工具结果 "1. result"
        let messages = vec![
            Message::User("hi".into()),
            Message::Assistant(vec![
                Block::Text("searching".into()),
                Block::ToolUse {
                    id: "call_1".into(),
                    name: "web_search".into(),
                    input: json!({"query": "x"}),
                },
            ]),
            Message::ToolResults(vec![("call_1".into(), "1. result".into())]),
        ];

        // 调用转换函数
        let out = to_openai_messages(&messages, "sys");

        // 提取所有消息的 role 字段，断言顺序正确
        // out.iter() 创建不可变迭代器
        // .map(...) 将每个 JSON 值映射为 role 字符串切片
        // .collect::<Vec<&str>>() 收集为向量
        let roles: Vec<&str> = out.iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool"]);

        // 断言助手消息的 content 为 "searching"
        assert_eq!(out[2]["content"], "searching");

        // 断言第一个工具调用的函数名为 "web_search"
        assert_eq!(out[2]["tool_calls"][0]["function"]["name"], "web_search");

        // 断言参数字符串正确序列化
        assert_eq!(
            out[2]["tool_calls"][0]["function"]["arguments"],
            r#"{"query":"x"}"#
        );

        // 断言工具结果消息的 tool_call_id 和 content
        assert_eq!(out[3]["tool_call_id"], "call_1");
        assert_eq!(out[3]["content"], "1. result");
    }

    // 测试 2：助手消息只有工具调用没有文本时，content 应为 JSON Null
    #[test]
    fn assistant_without_text_has_null_content() {
        let messages = vec![Message::Assistant(vec![Block::ToolUse {
            id: "c".into(),
            name: "bash".into(),
            input: json!({"cmd": "ls"}),
        }])];
        let out = to_openai_messages(&messages, "sys");
        assert_eq!(out[1]["content"], Value::Null);
    }

    // 测试 3：工具调用的 arguments 不是合法 JSON 时，应降级为空对象 {}
    #[test]
    fn normalizes_response_with_bad_tool_arguments() {
        let data = json!({
            "choices": [{
                "message": {
                    "content": "hello",
                    "tool_calls": [{
                        "id": "call_9",
                        "function": {"name": "read", "arguments": "not json"}
                    }]
                }
            }]
        });
        let blocks = from_openai_response(&data).unwrap();
        assert_eq!(blocks.len(), 2);

        // 验证第一个块是文本 "hello"
        match &blocks[0] {
            Block::Text(t) => assert_eq!(t, "hello"),
            _ => panic!("expected text block"),
        }

        // 验证第二个块是工具调用，参数为空对象
        match &blocks[1] {
            Block::ToolUse { id, name, input } => {
                assert_eq!(id, "call_9");
                assert_eq!(name, "read");
                assert_eq!(input, &json!({}));
            }
            _ => panic!("expected tool_use block"),
        }
    }
}