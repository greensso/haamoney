// ============================================================================
// src/ansi.rs — Rust 学习级别逐行注释
// 定义终端 ANSI 颜色转义码常量，用于彩色输出。
// ============================================================================

// pub const 定义公开的编译期常量，生命周期为整个程序运行期间。
// &str 是字符串切片，指向程序二进制中嵌入的字符串字面量。
// ANSI 转义码以 \x1b（ESC 字符）开头，后跟 [ 和参数，以 m 结尾。

// 重置所有颜色和样式
pub const RESET: &str = "\x1b[0m";
// 加粗（粗体）
pub const BOLD: &str = "\x1b[1m";
// 暗色（昏暗）
pub const DIM: &str = "\x1b[2m";
// 蓝色
pub const BLUE: &str = "\x1b[34m";
// 青色（蓝绿色）
pub const CYAN: &str = "\x1b[36m";
// 绿色
pub const GREEN: &str = "\x1b[32m";
// 红色
pub const RED: &str = "\x1b[31m";
// 黄色
pub const YELLOW: &str = "\x1b[33m";
// 品红色（紫红色）
pub const MAGENTA: &str = "\x1b[35m";