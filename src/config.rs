// ============================================================================
// src/config.rs — 配置文件读取
// ============================================================================

use crate::ansi::{DIM, RED, RESET};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// API 类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiType {
    /// OpenAI 兼容格式
    OpenAI,
    /// Anthropic 格式
    Anthropic,
}

impl Default for ApiType {
    fn default() -> Self {
        ApiType::OpenAI
    }
}

/// 模型供应商配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// 供应商名称，如 "deepseek"、"openai"、"anthropic"
    pub name: String,
    /// API 类型
    #[serde(default)]
    pub api_type: ApiType,
    /// API 基础 URL，如 "https://api.deepseek.com/v1"
    pub base_url: String,
    /// API Key 环境变量名，如 "DEEPSEEK_API_KEY"
    pub api_key_env: String,
    /// 默认模型名称
    pub default_model: String,
}

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// 当前使用的供应商
    pub provider: String,
    /// 供应商列表
    pub providers: Vec<ProviderConfig>,
    /// 当前模型（可选，覆盖供应商的默认模型）
    pub model: Option<String>,
    /// 温度参数
    pub temperature: Option<f32>,
    /// 最大 token 数
    pub max_tokens: Option<u32>,
    /// API 类型（可选，覆盖供应商的默认类型）
    pub api_type: Option<ApiType>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            provider: "deepseek".to_string(),
            providers: vec![ProviderConfig {
                name: "deepseek".to_string(),
                api_type: ApiType::OpenAI,
                base_url: "https://api.deepseek.com/v1".to_string(),
                api_key_env: "DEEPSEEK_API_KEY".to_string(),
                default_model: "deepseek-chat".to_string(),
            }],
            model: None,
            temperature: Some(0.7),
            max_tokens: Some(4096),
            api_type: None,
        }
    }
}

/// 获取配置文件路径
/// 优先级：当前目录 > 用户主目录 .haamoney > 默认
fn config_path() -> PathBuf {
    // 1. 当前工作目录下的 haamoney.json
    let cwd_config = std::env::current_dir().unwrap_or_default().join("haamoney.json");
    if cwd_config.exists() {
        return cwd_config;
    }

    // 2. 用户主目录下的 .haamoney/config.json
    if let Some(home_dir) = dirs::home_dir() {
        let user_config = home_dir.join(".haamoney").join("config.json");
        if user_config.exists() {
            return user_config;
        }
        // 返回目标路径（用于创建默认配置）
        return user_config;
    }

    // 3. 回退到当前目录
    cwd_config
}

/// 读取配置文件，不存在则创建默认配置
pub fn load_config() -> AppConfig {
    let path = config_path();

    if path.exists() {
        match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str(&content) {
                Ok(config) => {
                    eprintln!("{DIM}已加载配置: {}{RESET}", path.display());
                    return config;
                }
                Err(e) => {
                    eprintln!("{RED}配置文件解析失败: {}，使用默认配置{RESET}", e);
                }
            },
            Err(e) => {
                eprintln!("{RED}读取配置文件失败: {}，使用默认配置{RESET}", e);
            }
        }
    } else {
        // 创建默认配置文件
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let default_config = AppConfig::default();
        if let Ok(json) = serde_json::to_string_pretty(&default_config) {
            let _ = fs::write(&path, json);
            eprintln!("{DIM}已创建默认配置文件: {}{RESET}", path.display());
        }
        return default_config;
    }

    AppConfig::default()
}

/// 根据配置获取当前使用的模型名称
pub fn get_current_model(config: &AppConfig) -> String {
    if let Some(model) = &config.model {
        return model.clone();
    }
    // 从 providers 中找到当前 provider 的默认模型
    config
        .providers
        .iter()
        .find(|p| p.name == config.provider)
        .map(|p| p.default_model.clone())
        .unwrap_or_else(|| "deepseek-chat".to_string())
}

/// 根据配置获取当前 provider 的 base_url
pub fn get_base_url(config: &AppConfig) -> String {
    config
        .providers
        .iter()
        .find(|p| p.name == config.provider)
        .map(|p| p.base_url.clone())
        .unwrap_or_else(|| "https://api.deepseek.com/v1".to_string())
}

/// 根据配置获取当前 provider 的 API Key 环境变量名
pub fn get_api_key_env(config: &AppConfig) -> String {
    config
        .providers
        .iter()
        .find(|p| p.name == config.provider)
        .map(|p| p.api_key_env.clone())
        .unwrap_or_else(|| "DEEPSEEK_API_KEY".to_string())
}

/// 根据配置获取当前使用的 API 类型
pub fn get_api_type(config: &AppConfig) -> ApiType {
    // 优先使用全局 api_type
    if let Some(api_type) = &config.api_type {
        return api_type.clone();
    }
    // 否则使用 provider 的 api_type
    config
        .providers
        .iter()
        .find(|p| p.name == config.provider)
        .map(|p| p.api_type.clone())
        .unwrap_or_default()
}