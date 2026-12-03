// ============================================================================
// src/main.rs — Rust 学习级别逐行注释
// 程序入口：REPL 循环、对话管理、终端渲染。
// 适合 Rust 初学者阅读，每一部分都有详细中文注释说明。
// ============================================================================

// 声明本 crate 内的子模块。
// mod 关键字定义模块，Rust 会在同名的 .rs 文件中查找该模块的内容。
// 没有 pub 表示这些模块对本 crate 内可见，对外不可见。
mod ansi;
mod api;
mod config;
mod tools;
mod web;

// 导入其他模块中的公开项。
// use 关键字将名称引入当前作用域，避免每次都写全路径。
// ansi 模块导出 ANSI 颜色常量，用于终端彩色输出。
use ansi::{BLUE, BOLD, CYAN, DIM, GREEN, MAGENTA, RED, RESET, YELLOW};
use config::{load_config, get_current_model, get_base_url, get_api_key_env, get_api_type, ApiType};
// api 模块导出 Block 和 Message 枚举，表示对话中的内容块和消息。
use api::{Block, Message};
// serde_json::Value 表示任意 JSON 值，用于处理工具输入参数。
use serde_json::Value;
// 导入标准库的 IO 相关类型：
// io - 输入输出模块
// BufRead - 带缓冲的读取 trait，提供 read_line 等方法
// Write - 写入 trait，提供 flush 等方法
use std::io::{self, BufRead, Write};

// ============================================================================
// 辅助函数
// ============================================================================

// separator() 生成一个与终端宽度相匹配的分隔线字符串。
// 返回 String（堆分配的可变字符串）。
fn separator() -> String {
    // terminal_size::terminal_size() 返回 Option<(Width, Height)>
    // .map(...) 对 Option 内部的值应用闭包转换
    // 解构 (terminal_size::Width(w), _) 提取宽度 w，忽略高度
    // w as usize 将 u16 转换为 usize（as 是 Rust 的类型转换运算符）
    // unwrap_or(80) 如果获取终端大小失败，使用默认值 80
    // .min(80) 确保宽度不超过 80
    let width = terminal_size::terminal_size()
        .map(|(terminal_size::Width(w), _)| w as usize)
        .unwrap_or(80)
        .min(80);
    // format! 宏格式化字符串：
    // {DIM} 启用暗色，{RESET} 重置颜色
    // "─".repeat(width) 重复字符 width 次
    format!("{DIM}{}{RESET}", "─".repeat(width))
}

// render_markdown() 进行极简的 Markdown 渲染，目前只处理 **粗体**。
// 参数 text: &str 是字符串切片（借用，不拥有所有权）。
// 返回 String（渲染后的新字符串）。
fn render_markdown(text: &str) -> String {
    // regex::Regex::new 编译正则表达式，返回 Result
    // unwrap() 如果正则非法则 panic（这里正则是硬编码的，保证合法）
    let re = regex::Regex::new(r"\*\*(.+?)\*\*").unwrap();
    // replace_all 替换所有匹配项，接受一个闭包作为替换函数
    // caps: &regex::Captures 是捕获组，caps[1] 是第一个括号匹配的内容
    // .into_owned() 将 Cow<str> 转换为拥有所有权的 String
    re.replace_all(text, |caps: &regex::Captures| {
        format!("{BOLD}{}{RESET}", &caps[1])
    })
    .into_owned()
}

// capitalize() 将字符串首字母大写，其余小写。
fn capitalize(s: &str) -> String {
    // s.chars() 创建字符迭代器（按 Unicode 标量值迭代，不是字节）
    let mut chars = s.chars();
    // match chars.next() 获取第一个字符
    match chars.next() {
        Some(first) => {
            // first.to_uppercase() 返回大写迭代器，collect 收集为 String
            // &chars.as_str().to_lowercase() 其余部分转小写
            // + 将两个字符串拼接
            first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
        }
        None => String::new(), // 空字符串返回空字符串
    }
}

// first_arg_preview() 提取工具输入参数的第一个值的前 50 个字符作为预览。
fn first_arg_preview(input: &Value) -> String {
    // input.as_object() 如果 Value 是 JSON 对象，返回 Option<&Map<String, Value>>
    // .and_then(|m| m.values().next()) 获取第一个值（如果有）
    let value = input.as_object().and_then(|m| m.values().next());
    // match 处理三种情况：
    let text = match value {
        Some(Value::String(s)) => s.clone(),      // 字符串直接克隆
        Some(v) => v.to_string(),                  // 其他类型调用 to_string()
        None => String::new(),                     // 没有值返回空字符串
    };
    // .chars().take(50).collect() 取前 50 个字符并收集为 String
    text.chars().take(50).collect()
}

// result_preview() 对工具执行结果进行预览截断。
fn result_preview(result: &str) -> String {
    // result.split('\n') 按换行符分割，返回迭代器
    // let mut lines = ... 创建可变迭代器
    let mut lines = result.split('\n');
    // lines.next() 获取第一行，unwrap_or("") 如果没有则返回空字符串
    let first = lines.next().unwrap_or("");
    // lines.count() 消耗剩余迭代器并返回剩余行数
    let rest = lines.count();
    // first.chars().count() 计算第一行的字符数
    let first_len = first.chars().count();
    // 取前 60 个字符作为预览
    let mut preview: String = first.chars().take(60).collect();
    // 如果还有剩余行，追加提示
    if rest > 0 {
        preview.push_str(&format!(" ... +{rest} lines"));
    } else if first_len > 60 {
        preview.push_str("...");
    }
    preview
}

// ============================================================================
// 核心对话逻辑
// ============================================================================

// agent_turn() 执行单轮 AI 对话：调用 API、处理工具调用、更新对话历史。
// 参数：
//   messages: &mut Vec<Message> —— 可变引用，允许修改对话历史
//   system_prompt: &str —— 系统提示词
//   model: &str —— 模型名称
//   base_url: &str —— API 基础 URL
//   api_key: &str —— API Key
//   api_type: &ApiType —— API 类型引用
// 返回值：Result<(), String> —— 成功返回 ()，失败返回错误字符串
fn agent_turn(
    messages: &mut Vec<Message>,
    system_prompt: &str,
    model: &str,
    base_url: &str,
    api_key: &str,
    api_type: &ApiType,
) -> Result<(), String> {
    // loop 无限循环，支持多轮工具调用（助手调用工具 -> 返回结果 -> 助手继续）
    loop {
        // 调用 API 获取助手回复的 Block 列表
        // ? 运算符：如果是 Err，提前返回错误；如果是 Ok，解包继续
        let blocks = api::call_api(messages, system_prompt, model, base_url, api_key, api_type.clone())?;
        let mut tool_results = Vec::new(); // 收集工具执行结果

        // 遍历助手回复的每个内容块
        // &blocks 借用，block 的类型是 &Block
        for block in &blocks {
            match block {
                // 文本块：直接打印到终端
                Block::Text(text) => {
                    // \n 换行，{CYAN} 青色，⏺ 录制符号，{RESET} 重置颜色
                    // render_markdown(text) 简单渲染粗体
                    println!("\n{CYAN}⏺{RESET} {}", render_markdown(text));
                }
                // 工具调用块：打印工具名，执行工具，收集结果
                Block::ToolUse { id, name, input } => {
                    // 打印工具调用信息：绿色工具名 + 暗色参数预览
                    println!(
                        "\n{GREEN}⏺ {}{RESET}({DIM}{}{RESET})",
                        capitalize(name),
                        first_arg_preview(input)
                    );
                    // 调用 tools::run_tool 执行工具，返回结果字符串
                    let result = tools::run_tool(name, input);
                    // 打印工具结果预览：暗色箭头 + 结果
                    println!("  {DIM}⎿  {}{RESET}", result_preview(&result));
                    // 将 (id, result) 推入工具结果向量
                    // id.clone() 克隆字符串（因为 id 是借用的，需要拥有所有权）
                    tool_results.push((id.clone(), result));
                }
            }
        }

        // 将助手回复（所有 Block）作为一条 Assistant 消息推入对话历史
        messages.push(Message::Assistant(blocks));

        // 如果没有工具调用，对话结束，跳出循环
        if tool_results.is_empty() {
            break;
        }
        // 否则将工具结果作为 ToolResults 消息推入对话历史，继续下一轮
        messages.push(Message::ToolResults(tool_results));
    }
    Ok(()) // 成功返回单元类型 ()
}

// print_logo() 打印用字符拼成的大号彩色 "HAAMONEY" logo，带立体阴影效果。
// 使用 █ ▓ ▒ ░ ▄ ▀ ▌ ▐ 等字符营造 3D 深度感。
// 每个字母固定 7 列 × 7 行：左侧面(1) + 正面(5) + 右侧面(1)
fn print_logo() {
    // print_logo() 打印用字符拼成的大号彩色 "HAAMONEY" logo，带立体阴影效果。
    // 使用 █ ░ ▌ ▐ ▀ ▒ 等字符营造 3D 深度感。
    // 每个字母固定 7 列 × 7 行：左侧面(1) + 正面(5) + 右侧面(1)
    // 字符含义：
    // █ - 正面亮面    ░ - 正面高光/空白
    // ▌ - 左侧面      ▐ - 右侧面
    // ▀ - 顶面高光    ▒ - 底面投影阴影
    //
    // 定义 8 个字母在 5×5 核心网格上的像素图（true=亮面，false=空）
    // 索引：H A A M O N E Y
    let letter_pixels: [[[bool; 5]; 5]; 8] = [
        // H
        [
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, true, true, true, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
        ],
        // A
        [
            [false, true, true, true, false],
            [true, false, false, false, true],
            [true, true, true, true, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
        ],
        // A (第二个)
        [
            [false, true, true, true, false],
            [true, false, false, false, true],
            [true, true, true, true, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
        ],
        // M
        [
            [true, false, false, false, true],
            [true, true, false, true, true],
            [true, false, true, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
        ],
        // O
        [
            [false, true, true, true, false],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [false, true, true, true, false],
        ],
        // N
        [
            [true, false, false, false, true],
            [true, true, false, false, true],
            [true, false, true, false, true],
            [true, false, false, true, true],
            [true, false, false, false, true],
        ],
        // E
        [
            [true, true, true, true, true],
            [true, false, false, false, false],
            [true, true, true, true, true],
            [true, false, false, false, false],
            [true, true, true, true, true],
        ],
        // Y
        [
            [true, false, false, false, true],
            [true, false, false, false, true],
            [false, true, true, true, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
        ],
    ];

    // 每个字母的主色调（正面颜色）：红、黄、绿、青、蓝、品红、红、黄
    // 对应 H A A M O N E Y
    let colors = [RED, YELLOW, GREEN, CYAN, BLUE, MAGENTA, RED, YELLOW];
    // 左侧面色（较暗，模拟阴影面）：深红、深黄/褐、深绿、深青、深蓝、深品红、深红、深黄/褐
    // 使用 256 色模式：\x1b[38;5;<color_id>m
    let left_colors = [
        "\x1b[38;5;52m",  // 深红
        "\x1b[38;5;94m",  // 深黄/褐
        "\x1b[38;5;22m",  // 深绿
        "\x1b[38;5;23m",  // 深青
        "\x1b[38;5;17m",  // 深蓝
        "\x1b[38;5;53m",  // 深品红
        "\x1b[38;5;52m",  // 深红
        "\x1b[38;5;94m",  // 深黄/褐
    ];
    // 右侧面色（中等暗度，模拟侧光面）：暗红、暗黄、暗绿、暗青、暗蓝、暗品红、暗红、暗黄
    let right_colors = [
        "\x1b[38;5;88m",  // 暗红
        "\x1b[38;5;100m", // 暗黄
        "\x1b[38;5;28m",  // 暗绿
        "\x1b[38;5;30m",  // 暗青
        "\x1b[38;5;18m",  // 暗蓝
        "\x1b[38;5;54m",  // 暗品红
        "\x1b[38;5;88m",  // 暗红
        "\x1b[38;5;100m", // 暗黄
    ];
    // 顶面高光色（亮白，ANSI 97 = 高亮白）
    let highlight = "\x1b[97m";
    // 底面阴影色（暗灰，使用 DIM 常量）
    let shadow_color = DIM;

    // 7 行输出：顶面(1) + 核心5行 + 底面投影(1)
    // row_idx: 0=顶面, 1-5=核心行, 6=底面
    for row_idx in 0..7 {
        let mut line = String::new();
        // 遍历 8 个字母：H A A M O N E Y
        for letter_idx in 0..8 {
            // 根据行类型选择颜色：
            // - 第 0 行（顶面）：全亮白
            // - 第 6 行（底面）：全暗灰
            // - 中间 5 行：正面用主色，左侧面用深色，右侧面用中暗色
            let (main_color, left_color, right_color) = if row_idx == 0 {
                (highlight, highlight, highlight)
            } else if row_idx == 6 {
                (shadow_color, shadow_color, shadow_color)
            } else {
                (colors[letter_idx], left_colors[letter_idx], right_colors[letter_idx])
            };

            // 构建这一行的 7 列：左侧面(1) + 正面(5) + 右侧面(1)
            // 顶面和底面不显示侧面，只有正面 7 列
            let mut rendered = String::new();

            if row_idx == 0 {
                // 顶面高光行：无侧面，7 列全亮白高光字符 ▀
                rendered.push_str(highlight);
                rendered.push_str("▀▀▀▀▀▀▀"); // 7 列全高光
                rendered.push_str(main_color);
            } else if row_idx == 6 {
                // 底面投影行：无侧面，7 列全阴影字符 ▒
                rendered.push_str(shadow_color);
                rendered.push_str("▒▒▒▒▒▒▒"); // 7 列全阴影
                rendered.push_str(main_color);
            } else {
                // 核心 5 行（row_idx 1-5 对应 pixel_row 0-4）：
                // 左侧面字符 ▌
                rendered.push_str(left_color);
                rendered.push('▌');
                rendered.push_str(main_color);

                // 正面 5 列：从 letter_pixels[letter_idx][pixel_row][col] 读取
                // pixel_row = row_idx - 1，将 1..5 映射到 0..4
                let pixel_row = row_idx - 1; // 0..4
                for col in 0..5 {
                    if letter_pixels[letter_idx][pixel_row][col] {
                        // 像素为 true：绘制亮面字符 █
                        rendered.push('█');
                    } else {
                        // 像素为 false：绘制高光/空白字符 ░
                        rendered.push('░');
                    }
                }

                // 右侧面字符 ▐
                rendered.push_str(right_color);
                rendered.push('▐');
                rendered.push_str(main_color);
            }

            // 将渲染好的字母加入行字符串
            line.push_str(main_color);
            line.push_str(&rendered);
            line.push_str(RESET); // 重置颜色，避免影响下一个字母
            line.push(' '); // 字母间留一个空格
        }
        // 整行加粗输出
        println!("{BOLD}{}{RESET}", line);
    }
}

// ============================================================================
// main() — 程序入口
// ============================================================================

fn main() {
    // 加载配置文件
    let config = load_config();

    // 从配置获取模型信息
    let mut model = get_current_model(&config);
    let mut base_url = get_base_url(&config);
    let mut api_key_env = get_api_key_env(&config);
    let mut api_type = get_api_type(&config);
    // 从环境变量读取 API Key
    let mut api_key = std::env::var(&api_key_env).unwrap_or_default();

    // 获取当前工作目录
    // unwrap_or_default() 失败时返回默认值（空 PathBuf）
    let cwd = std::env::current_dir().unwrap_or_default();

    // 打印大号彩色字符 logo
    print_logo();
    println!();

    // 欢迎语
    println!("{BOLD}{CYAN}欢迎使用 haamoney —— 终端 AI 编程助手{RESET}");
    println!("{DIM}输入代码问题、重构需求或直接让我写代码，我会调用工具协助完成。{RESET}");
    println!();

    // 系统信息
    let version = env!("CARGO_PKG_VERSION");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = std::env::consts::FAMILY;
    println!("{BOLD}版本:{RESET}     {GREEN}v{version}{RESET}");
    println!("{BOLD}操作系统:{RESET}  {GREEN}{os}{RESET} ({family})");
    println!("{BOLD}架构:{RESET}      {GREEN}{arch}{RESET}");
    println!("{BOLD}供应商:{RESET}    {GREEN}{}{RESET}", config.provider);
    println!("{BOLD}API 类型:{RESET}  {GREEN}{}{RESET}", match api_type { ApiType::OpenAI => "OpenAI", ApiType::Anthropic => "Anthropic" });
    println!("{BOLD}模型:{RESET}      {GREEN}{model}{RESET}");
    println!("{BOLD}API 地址:{RESET}  {GREEN}{base_url}{RESET}");
    println!("{BOLD}API Key:{RESET}   {GREEN}${api_key_env}{RESET}");
    println!("{BOLD}工作目录:{RESET}  {GREEN}{}{RESET}", cwd.display());
    println!();
    println!("{DIM}GitHub: https://github.com/greensso/haamoney{RESET}");
    println!();

    // 构造系统提示词，包含当前工作目录和今天的日期
    // chrono::Local::now().format("%Y-%m-%d") 获取本地日期并格式化
    let system_prompt = format!(
        "Concise coding assistant. cwd: {} Today is {}. \
         Use web_search for current or external information, and web_fetch \
         to read a promising result in full; cite the URLs you used.",
        cwd.display(),
        chrono::Local::now().format("%Y-%m-%d")
    );

    // 创建空的对话历史向量
    // Vec::new() 与 Vec::new() 相同，显式标注类型
    let mut messages: Vec<Message> = Vec::new();

    // 获取标准输入句柄
    // io::stdin() 返回 Stdin 类型
    let stdin = io::stdin();

    // 主 REPL 循环：不断读取用户输入并处理
    loop {
        // 打印分隔线
        println!("{}", separator());
        // 打印提示符 ❯，蓝色加粗
        // print! 不换行，需要手动 flush
        print!("{BOLD}{BLUE}❯{RESET} ");
        // 刷新标准输出缓冲区，确保提示符立即显示
        let _ = io::stdout().flush();

        // 创建可变字符串存储用户输入
        let mut input = String::new();

        // 读取一行输入
        // stdin.lock() 获取标准输入的锁
        // read_line(&mut input) 将读取的内容追加到 input
        // match 处理三种情况：
        //   Ok(0) - 读到 EOF（如 Ctrl+D），退出循环
        //   Err(_) - 读取错误，退出循环
        //   Ok(_) - 正常读取，继续处理
        match stdin.lock().read_line(&mut input) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }

        // 打印分隔线
        println!("{}", separator());

        // input.trim() 去除首尾空白（包括换行符）
        let input = input.trim();

        // 如果输入为空，跳过本轮
        if input.is_empty() {
            continue;
        }

        // 处理退出命令
        if input == "/q" || input == "exit" {
            break;
        }

        // 处理清空对话命令
        if input == "/c" {
            messages.clear(); // 清空向量
            println!("{GREEN}⏺ Cleared conversation{RESET}");
            continue;
        }

        // 处理切换模型命令：/model [provider] [model_name]
        // 无参数：显示当前模型和可用供应商列表
        // 1 个参数：切换到指定 provider，使用其默认模型
        // 2 个参数：切换到指定 provider 并使用指定模型
        if input.starts_with("/model") {
            // split_whitespace() 按空白字符分割，自动处理多个空格
            // collect() 将迭代器收集为 Vec<&str>
            let parts: Vec<&str> = input.split_whitespace().collect();
            if parts.len() == 1 {
                // 显示当前模型和可用模型
                println!("{BOLD}当前模型:{RESET} {}", model);
                println!("{BOLD}供应商:{RESET} {}", config.provider);
                println!("{BOLD}可用供应商:{RESET}");
                // 遍历配置中的所有供应商
                for p in &config.providers {
                    // 当前使用的供应商标记 *
                    let marker = if p.name == config.provider { " *" } else { "" };
                    println!("  {}{marker}", p.name);
                    println!("    默认模型: {}", p.default_model);
                    println!("    API 类型: {:?}", p.api_type);
                }
                println!("{DIM}用法: /model <provider> [model_name]{RESET}");
                continue;
            } else if parts.len() >= 2 {
                let new_provider = parts[1];
                // 如果提供了第三个参数，作为自定义模型名；否则为空字符串
                let new_model = if parts.len() >= 3 { parts[2] } else { "" };
                
                // 在配置的 providers 中查找匹配的供应商
                // find() 返回 Option<&ProviderConfig>
                if let Some(provider) = config.providers.iter().find(|p| p.name == new_provider) {
                    // 更新内存中的配置变量（不写入文件）
                    // 如果指定了模型名则使用，否则用供应商的默认模型
                    model = if !new_model.is_empty() { new_model.to_string() } else { provider.default_model.clone() };
                    base_url = provider.base_url.clone();
                    api_key_env = provider.api_key_env.clone();
                    api_type = provider.api_type.clone();
                    // 从环境变量读取新的 API Key
                    api_key = std::env::var(&api_key_env).unwrap_or_default();
                    
                    println!("{GREEN}⏺ 已切换到供应商: {new_provider}{RESET}");
                    println!("{GREEN}⏺ 模型: {model}{RESET}");
                    println!("{GREEN}⏺ API 地址: {base_url}{RESET}");
                    println!("{GREEN}⏺ API 类型: {:?}{RESET}", api_type);
                    println!("{GREEN}⏺ API Key 环境变量: ${api_key_env}{RESET}");
                    // 检查 API Key 是否为空（环境变量未设置）
                    if api_key.is_empty() {
                        println!("{YELLOW}⚠ 警告: 环境变量 ${api_key_env} 未设置{RESET}");
                    }
                    println!("{DIM}注意: 修改仅在当前会话生效，持久化请编辑 ~/.haamoney/config.json{RESET}");
                } else {
                    println!("{RED}⏺ 未知供应商: {new_provider}{RESET}");
                    // 显示所有可用供应商名称
                    println!("{DIM}可用供应商: {}{RESET}", config.providers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "));
                }
                continue;
            }
        }

        // 将用户输入作为 User 消息推入对话历史
        // input.to_string() 将 &str 转换为拥有所有权的 String
        messages.push(Message::User(input.to_string()));

        // 执行单轮对话，如果出错打印红色错误信息
        if let Err(err) = agent_turn(&mut messages, &system_prompt, &model, &base_url, &api_key, &api_type) {
            println!("{RED}⏺ Error: {err}{RESET}");
        }
        println!(); // 打印空行分隔
    }
}