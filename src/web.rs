// ============================================================================
// src/web.rs — Rust 学习级别逐行注释
// Web 层：网页搜索、网页抓取、HTML 清洗、重定向处理。
// 适合 Rust 初学者阅读，每一部分都有详细中文注释说明。
// ============================================================================

// 导入 scraper 库的 HTML 解析类型
use scraper::{Html, Node, Selector};
// 导入 serde_json 的 Value 类型（工具参数）
use serde_json::Value;
// 导入标准库哈希映射（用于搜索结果去重和评分）
use std::collections::HashMap;
// 导入 OnceLock（用于正则表达式的单例初始化，线程安全）
use std::sync::OnceLock;
// 导入 Duration（用于 HTTP 超时设置）
use std::time::Duration;
// 导入 url 库的 Url 类型（URL 解析和拼接）
use url::Url;

// ============================================================================
// 常量定义
// ============================================================================

// USER_AGENT：HTTP 请求的 User-Agent 头，模拟浏览器以避免被搜索引擎拦截
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

// BING_ENDPOINTS：必备搜索引擎的备用端点列表
const BING_ENDPOINTS: &[&str] = &[
    "https://cn.bing.com/search?q={query}",
    "https://www.bing.com/search?q={query}",
];

// DDG_ENDPOINTS：DuckDuckGo 搜索引擎的备用端点列表
const DDG_ENDPOINTS: &[&str] = &[
    "https://lite.duckduckgo.com/lite/",
    "https://html.duckduckgo.com/html/",
];

// ============================================================================
// 数据结构
// ============================================================================

// SearchHit 表示一条搜索结果，包含标题、URL 和摘要
struct SearchHit {
    title: String,
    url: String,
    snippet: String,
}

// ============================================================================
// HTTP 请求辅助函数
// ============================================================================

// http_get() 发送 HTTP GET 或 POST 请求并返回响应文本。
// 参数：
//   url: 目标 URL
//   form: 可选的表单数据（用于 POST 请求）
//   timeout_secs: 超时秒数
// 返回值：Result<String, String> —— 成功返回 HTML 文本，失败返回错误信息
fn http_get(url: &str, form: Option<&[(&str, &str)]>, timeout_secs: u64) -> Result<String, String> {
    // 创建 reqwest 阻塞式客户端构建器
    // .timeout() 设置请求超时
    // .user_agent() 设置 User-Agent 头
    // .build() 构建客户端，map_err 将构建错误转为字符串
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;

    // 根据是否有表单数据决定使用 POST 还是 GET
    let request = match form {
        Some(data) => client.post(url).form(data), // POST 请求，携带表单
        None => client.get(url),                    // GET 请求
    };

    // 设置 Accept 和 Accept-Language 头，发送请求
    let response = request
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
        .send()
        .map_err(|e| e.to_string())?;

    // 读取响应体为文本
    response.text().map_err(|e| e.to_string())
}

// ============================================================================
// URL 编码与解析辅助函数
// ============================================================================

// quote_plus() 将字符串编码为 URL 查询参数格式（application/x-www-form-urlencoded）
fn quote_plus(s: &str) -> String {
    // url::form_urlencoded::byte_serialize 对字节进行百分比编码
    // collect() 收集为 String
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

// sel() 解析 CSS 选择器字符串，返回 Selector 对象
// unwrap() 如果选择器非法则 panic（这里选择器是硬编码的，保证合法）
fn sel(s: &str) -> Selector {
    Selector::parse(s).unwrap()
}

// text_of() 提取元素的所有文本内容并连接
fn text_of(elem: scraper::ElementRef) -> String {
    // elem.text() 返回文本节点迭代器，collect() 连接为字符串
    elem.text().collect()
}

// clean_ddg_url() 清理 DuckDuckGo 的重定向 URL，提取真实目标地址
fn clean_ddg_url(href: &str) -> String {
    if href.is_empty() {
        return String::new();
    }
    let mut href = href.to_string();
    // 如果以 // 开头，补全 https: 前缀
    if href.starts_with("//") {
        href = format!("https:{href}");
    }
    // 如果是 DuckDuckGo 的重定向链接，从查询参数 uddg 中提取真实 URL
    if href.contains("duckduckgo.com/l/") {
        if let Ok(parsed) = Url::parse(&href) {
            // query_pairs() 解析查询字符串，find 查找键为 "uddg" 的参数
            if let Some((_, target)) = parsed.query_pairs().find(|(k, _)| k == "uddg") {
                return target.into_owned();
            }
        }
    }
    href
}

// clean_so_url() 清理 360 搜索的 URL
fn clean_so_url(href: &str) -> String {
    if href.starts_with("//") {
        format!("https:{href}")
    } else if href.starts_with('/') {
        format!("https://www.so.com{href}")
    } else {
        href.to_string()
    }
}

// clean_bing_url() 清理必应搜索的 URL
fn clean_bing_url(href: &str) -> String {
    if href.starts_with("//") {
        format!("https:{href}")
    } else if href.starts_with('/') {
        format!("https://cn.bing.com{href}")
    } else {
        href.to_string()
    }
}

// ============================================================================
// 360 搜索解析
// ============================================================================

// parse_so() 解析 360 搜索结果页面 HTML
fn parse_so(page: &str) -> Vec<SearchHit> {
    // Html::parse_document 将 HTML 字符串解析为文档对象
    let doc = Html::parse_document(page);
    // 定义各种 CSS 选择器
    let li_sel = sel("li.res-list");           // 搜索结果列表项
    let title_sel = sel("h3.res-title");       // 标题
    let a_sel = sel("a");                      // 链接
    let snippet_sel = sel(".res-list-summary, .res-desc"); // 摘要
    let mut hits = Vec::new();

    // 遍历每个搜索结果项
    for li in doc.select(&li_sel) {
        // let ... else 模式：如果没有找到 h3，跳过本次循环
        let Some(h3) = li.select(&title_sel).next() else {
            continue;
        };
        let title = text_of(h3);
        // 提取链接 URL，优先使用 data-mdurl 属性，其次是 href
        let url = h3
            .select(&a_sel)
            .next()
            .map(|a| {
                clean_so_url(
                    a.value()
                        .attr("data-mdurl")
                        .or_else(|| a.value().attr("href"))
                        .unwrap_or(""),
                )
            })
            .unwrap_or_default();
        // 提取摘要
        let snippet = li
            .select(&snippet_sel)
            .next()
            .map(text_of)
            .unwrap_or_default();
        // 只有 URL 和标题都非空才加入结果
        if !url.is_empty() && !title.trim().is_empty() {
            hits.push(SearchHit {
                title,
                url,
                snippet,
            });
        }
    }
    hits
}

// ============================================================================
// 通用文本提取（用于必应解析）
// ============================================================================

// collect_text_skipping() 递归提取节点文本，跳过指定的选择器匹配元素
// 参数：
//   node: ego_tree 的节点引用
//   skip: 需要跳过的元素选择器（如 "阅读更多" 链接）
//   out: 输出字符串的可变引用
fn collect_text_skipping(node: ego_tree::NodeRef<scraper::Node>, skip: &Selector, out: &mut String) {
    // 如果是文本节点，直接追加文本
    if let Node::Text(text) = node.value() {
        out.push_str(&text);
        return;
    }
    // 如果是元素节点且匹配跳过选择器，直接返回（不处理子节点）
    if let Some(elem) = scraper::ElementRef::wrap(node) {
        if skip.matches(&elem) {
            return;
        }
    }
    // 递归处理所有子节点
    for child in node.children() {
        collect_text_skipping(child, skip, out);
    }
}

// ============================================================================
// 必应搜索解析
// ============================================================================

// parse_bing() 解析必应搜索结果页面 HTML
fn parse_bing(page: &str) -> Vec<SearchHit> {
    let doc = Html::parse_document(page);
    let li_sel = sel("li.b_algo");             // 搜索结果项
    let h2_sel = sel("h2");                    // 标题
    let a_sel = sel("a");                      // 链接
    let p_sel = sel("p");                      // 摘要段落
    let read_more_sel = sel("a.b_algoReadMore"); // "阅读更多" 链接（需要跳过）
    let mut hits = Vec::new();

    for li in doc.select(&li_sel) {
        let Some(h2) = li.select(&h2_sel).next() else {
            continue;
        };
        let title = text_of(h2);
        let url = h2
            .select(&a_sel)
            .next()
            .map(|a| clean_bing_url(a.value().attr("href").unwrap_or("")))
            .unwrap_or_default();
        let mut snippet = String::new();
        // 遍历段落，提取第一个非空段落作为摘要
        for p in li.select(&p_sel) {
            let mut text = String::new();
            collect_text_skipping(*p, &read_more_sel, &mut text);
            if !text.trim().is_empty() {
                snippet = text;
                break;
            }
        }
        if !url.is_empty() && !title.trim().is_empty() {
            hits.push(SearchHit {
                title,
                url,
                snippet,
            });
        }
    }
    hits
}

// ============================================================================
// DuckDuckGo 搜索解析
// ============================================================================

// parse_ddg() 解析 DuckDuckGo 搜索结果页面 HTML
fn parse_ddg(page: &str) -> Vec<SearchHit> {
    let doc = Html::parse_document(page);
    // 组合选择器：匹配结果链接或结果摘要
    let combined = sel("a.result-link, a.result__a, .result-snippet, .result__snippet");
    let mut hits: Vec<SearchHit> = Vec::new();

    for elem in doc.select(&combined) {
        let classes = elem.value().attr("class").unwrap_or("");
        // 判断是否为结果链接（a 标签且 class 包含 result-link 或 result__a）
        let is_link = elem.value().name() == "a"
            && classes
                .split_whitespace()
                .any(|c| c == "result-link" || c == "result__a");
        if is_link {
            let title = text_of(elem);
            let url = clean_ddg_url(elem.value().attr("href").unwrap_or(""));
            if !title.trim().is_empty() {
                hits.push(SearchHit {
                    title,
                    url,
                    snippet: String::new(), // 链接元素本身没有摘要，留空
                });
            }
        } else if let Some(last) = hits.last_mut() {
            // 如果是摘要元素，追加到最后一个搜索结果的 snippet
            last.snippet.push_str(&text_of(elem));
        }
    }
    hits
}

// ============================================================================
// 结果过滤与融合
// ============================================================================

// take_with_url() 过滤掉没有 URL 的结果，并限制数量
fn take_with_url(hits: Vec<SearchHit>, limit: usize) -> Vec<SearchHit> {
    hits.into_iter()
        .filter(|h| !h.url.is_empty()) // 只保留有 URL 的结果
        .take(limit)                   // 取前 limit 个
        .collect()                     // 收集为 Vec
}

// so_search() 使用 360 搜索
fn so_search(query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
    let url = format!("https://www.so.com/s?q={}", quote_plus(query));
    let page = http_get(&url, None, 10)?; // 10 秒超时
    Ok(take_with_url(parse_so(&page), limit))
}

// bing_search() 使用必应搜索，尝试多个备用端点
fn bing_search(query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
    let quoted = quote_plus(query);
    let mut problems = Vec::new(); // 记录所有端点的错误
    for endpoint in BING_ENDPOINTS {
        let url = endpoint.replace("{query}", &quoted);
        let page = match http_get(&url, None, 10) {
            Ok(page) => page,
            Err(err) => {
                problems.push(format!("{url}: {err}"));
                continue; // 尝试下一个端点
            }
        };
        let results = take_with_url(parse_bing(&page), limit);
        if !results.is_empty() {
            return Ok(results); // 只要有一个端点有结果就返回
        }
        problems.push(format!("{url}: no results parsed"));
    }
    // 所有端点都失败，返回汇总错误
    Err(problems.join("; "))
}

// ddg_search() 使用 DuckDuckGo 搜索
fn ddg_search(query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
    let mut problems = Vec::new();
    for endpoint in DDG_ENDPOINTS {
        // DDG lite 使用 POST 表单提交查询
        let page = match http_get(endpoint, Some(&[("q", query)]), 6) {
            Ok(page) => page,
            Err(err) => {
                problems.push(format!("{endpoint}: {err}"));
                continue;
            }
        };
        let results = take_with_url(parse_ddg(&page), limit);
        if !results.is_empty() {
            return Ok(results);
        }
        problems.push(format!("{endpoint}: no results parsed"));
    }
    Err(problems.join("; "))
}

// merge_results() 使用 RRF（Reciprocal Rank Fusion）算法融合多个搜索引擎的结果
fn merge_results(engine_results: Vec<Vec<SearchHit>>, limit: usize) -> Vec<SearchHit> {
    let mut order: Vec<String> = Vec::new();           // 记录 URL 首次出现的顺序
    let mut items: HashMap<String, SearchHit> = HashMap::new(); // URL -> 搜索结果
    let mut scores: HashMap<String, f64> = HashMap::new();      // URL -> RRF 分数
    let mut best_rank: HashMap<String, usize> = HashMap::new(); // URL -> 最佳排名

    // 遍历每个搜索引擎的结果
    for results in engine_results {
        // idx 是在该引擎中的排名（0-based），rank = idx + 1（1-based）
        for (idx, item) in results.into_iter().enumerate() {
            let rank = idx + 1;
            let url = item.url.trim().to_string();
            if url.is_empty() {
                continue;
            }
            // 去掉 URL 的片段标识符（#后面部分）作为去重键
            let key = url.split('#').next().unwrap_or(&url).to_string();
            if !items.contains_key(&key) {
                order.push(key.clone());
                items.insert(
                    key.clone(),
                    SearchHit {
                        title: item.title,
                        url,
                        snippet: item.snippet,
                    },
                );
            }
            // RRF 公式：1 / (60 + rank)，分数越高排名越靠前
            *scores.entry(key.clone()).or_insert(0.0) += 1.0 / (60.0 + rank as f64);
            // 记录该 URL 在所有引擎中的最佳排名
            best_rank
                .entry(key)
                .and_modify(|r| *r = (*r).min(rank))
                .or_insert(rank);
        }
    }

    // 按 RRF 分数降序排序，分数相同时按最佳排名升序
    order.sort_by(|a, b| {
        scores[b]
            .partial_cmp(&scores[a])
            .unwrap()
            .then(best_rank[a].cmp(&best_rank[b]))
    });

    // 取前 limit 个结果
    order
        .into_iter()
        .take(limit)
        .map(|key| items.remove(&key).unwrap())
        .collect()
}

// ============================================================================
// 文本清理辅助函数
// ============================================================================

// collapse_whitespace() 将连续空白字符折叠为单个空格，并去除首尾空白
fn collapse_whitespace(s: &str) -> String {
    // OnceLock 确保正则表达式只编译一次（线程安全的单例）
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\s+").unwrap())
        .replace_all(s, " ")
        .trim()
        .to_string()
}

// ============================================================================
// web_search 工具
// ============================================================================

// web_search() 工具：搜索网页并返回结果列表。
pub fn web_search(args: &Value) -> Result<String, String> {
    // 提取必填参数 query，并去除首尾空白
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .ok_or("missing argument: query")?
        .trim();
    // 读取可选参数 max_results，默认 5，限制在 1-10 之间
    let limit = args
        .get("max_results")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
        .unwrap_or(5)
        .clamp(1, 10) as usize;

    let mut problems = Vec::new();
    let mut engine_results = Vec::new();

    // 先尝试 360 和必应搜索
    // 数组中的每个元素是 (引擎名, 搜索函数指针)
    // as fn(&str, usize) -> Result<Vec<SearchHit>, String> 显式指定函数指针类型
    for (name, search) in [
        ("360", so_search as fn(&str, usize) -> Result<Vec<SearchHit>, String>),
        ("bing", bing_search),
    ] {
        match search(query, 10) {
            Ok(found) if !found.is_empty() => engine_results.push(found), // 有结果则加入
            Ok(_) => {}                                                    // 无结果，忽略
            Err(err) => problems.push(format!("{name}: {err}")),          // 错误记录
        }
    }

    // 如果前两个引擎都没有结果，尝试 DuckDuckGo
    if engine_results.is_empty() {
        match ddg_search(query, 10) {
            Ok(found) if !found.is_empty() => engine_results.push(found),
            Ok(_) => {}
            Err(err) => problems.push(format!("duckduckgo: {err}")),
        }
    }

    // 使用 RRF 算法融合结果
    let results = merge_results(engine_results, limit);

    // 如果最终没有结果，返回错误信息和所有问题
    if results.is_empty() {
        return Ok(format!(
            "web_search failed (network blocked or engine markup changed). \
             Try web_fetch on a direct URL instead.\n{}",
            problems.join("\n")
        ));
    }

    // 格式化输出：编号. 标题 / URL / 摘要
    let mut lines = Vec::new();
    for (idx, item) in results.iter().enumerate() {
        lines.push(format!(
            "{}. {}\n   {}\n   {}",
            idx + 1,
            collapse_whitespace(&item.title),
            item.url,
            collapse_whitespace(&item.snippet)
        ));
    }
    Ok(lines.join("\n"))
}

// ============================================================================
// 网页抓取与文本提取
// ============================================================================

// SKIP_TAGS：提取文本时需要跳过的标签（脚本、样式等不可见内容）
const SKIP_TAGS: &[&str] = &["script", "style", "noscript", "svg", "head", "template", "iframe"];

// BREAK_TAGS：遇到这些标签时插入换行符（块级元素）
const BREAK_TAGS: &[&str] = &[
    "p", "div", "br", "hr", "li", "tr", "td", "th", "h1", "h2", "h3", "h4", "h5", "h6", "section",
    "article", "header", "footer", "pre", "blockquote", "ul", "ol", "table", "nav", "aside",
];

// walk_text() 递归遍历 HTML DOM 树，提取可见文本。
// 跳过 SKIP_TAGS 中的标签，在 BREAK_TAGS 中的标签处插入换行。
fn walk_text(node: ego_tree::NodeRef<scraper::Node>, out: &mut String) {
    match node.value() {
        Node::Text(text) => {
            out.push_str(&text); // 文本节点直接追加
            return;
        }
        Node::Element(elem) => {
            let name = elem.name();
            if SKIP_TAGS.contains(&name) {
                return; // 跳过脚本、样式等
            }
            let is_break = BREAK_TAGS.contains(&name);
            if is_break {
                out.push('\n'); // 块级元素前插入换行
            }
            // 递归处理子节点
            for child in node.children() {
                walk_text(child, out);
            }
            if is_break {
                out.push('\n'); // 块级元素后插入换行
            }
            return;
        }
        _ => {}
    }
    // 其他节点类型（注释等）递归处理子节点
    for child in node.children() {
        walk_text(child, out);
    }
}

// html_to_text() 将 HTML 页面转换为纯文本。
fn html_to_text(page: &str) -> String {
    // 两个静态正则表达式，使用 OnceLock 确保只编译一次
    static SPACE_RE: OnceLock<regex::Regex> = OnceLock::new();
    static BLANK_RE: OnceLock<regex::Regex> = OnceLock::new();

    let doc = Html::parse_document(page);
    let mut chunks = String::new();
    walk_text(doc.tree.root(), &mut chunks); // 从根节点开始提取文本

    // 折叠连续空白字符为单个空格
    let text = SPACE_RE
        .get_or_init(|| regex::Regex::new(r"[ \t\r\f\v]+").unwrap())
        .replace_all(&chunks, " ");
    // 折叠多个空行为一个空行
    let text = BLANK_RE
        .get_or_init(|| regex::Regex::new(r"\n\s*\n+").unwrap())
        .replace_all(&text, "\n\n");
    text.trim().to_string()
}

// ============================================================================
// 重定向检测
// ============================================================================

// find_redirect() 在 HTML 页面中查找重定向目标 URL。
// 支持 meta refresh 和 JavaScript location.replace/assign。
fn find_redirect(page: &str) -> Option<String> {
    static META_RE: OnceLock<regex::Regex> = OnceLock::new();
    static URL_RE: OnceLock<regex::Regex> = OnceLock::new();
    static LOC_RE: OnceLock<regex::Regex> = OnceLock::new();

    // 匹配所有 <meta> 标签
    let meta_re = META_RE.get_or_init(|| regex::Regex::new(r"(?i)<meta\b[^>]*>").unwrap());
    // 匹配 url= 参数
    let url_re =
        URL_RE.get_or_init(|| regex::Regex::new(r#"(?i)url\s*=\s*["']?([^"'>\s]+)"#).unwrap());

    // 遍历所有 meta 标签，查找带 refresh 和 url= 的
    for tag in meta_re.find_iter(page) {
        let tag = tag.as_str();
        let lower = tag.to_lowercase();
        if lower.contains("refresh") && lower.contains("url=") {
            if let Some(caps) = url_re.captures(tag) {
                // 解码 HTML 实体（如 &amp; -> &）
                return Some(html_escape::decode_html_entities(&caps[1]).into_owned());
            }
        }
    }

    // 匹配 JavaScript 的 location.replace() 或 location.assign()
    let loc_re = LOC_RE.get_or_init(|| {
        regex::Regex::new(r#"(?i)location\.(?:replace|assign)\(\s*["']([^"']+)["']"#).unwrap()
    });
    loc_re
        .captures(page)
        .map(|caps| html_escape::decode_html_entities(&caps[1]).into_owned())
}

// ============================================================================
// web_fetch 工具
// ============================================================================

// web_fetch() 工具：抓取网页并返回可读文本。
pub fn web_fetch(args: &Value) -> Result<String, String> {
    // 提取必填参数 url，去除首尾空白
    let mut url = args
        .get("url")
        .and_then(Value::as_str)
        .ok_or("missing argument: url")?
        .trim()
        .to_string();

    // 如果 URL 没有协议前缀，自动补 https://
    if !url.starts_with("http://") && !url.starts_with("https://") {
        url = format!("https://{url}");
    }

    // 读取可选参数 max_chars，默认 6000 字符
    let limit = args
        .get("max_chars")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
        .unwrap_or(6000) as usize;

    let mut page = String::new();

    // 最多跟随 3 次重定向
    for _ in 0..3 {
        // 发送 HTTP GET 请求，20 秒超时
        page = http_get(&url, None, 20).map_err(|e| format!("fetch failed: {e}"))?;
        // 检查是否有重定向
        match find_redirect(&page) {
            Some(target) => {
                // 解析相对 URL 为绝对 URL
                url = Url::parse(&url)
                    .and_then(|base| base.join(&target))
                    .map(|u| u.to_string())
                    .unwrap_or(target);
            }
            None => break, // 没有重定向，退出循环
        }
    }

    // 提取页面可见文本
    let extracted = html_to_text(&page);
    let text = if extracted.is_empty() {
        page.trim().to_string() // 如果提取失败，返回原始 HTML
    } else {
        extracted
    };

    if text.is_empty() {
        return Ok("(empty page)".into());
    }

    // 如果文本超过限制，截断并提示总字符数
    let chars: Vec<char> = text.chars().collect();
    if chars.len() > limit {
        let head: String = chars[..limit].iter().collect();
        Ok(format!(
            "{head}\n...(truncated, {} chars total)",
            chars.len()
        ))
    } else {
        Ok(text)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // hit() 辅助函数：创建测试用的 SearchHit
    fn hit(title: &str, url: &str) -> SearchHit {
        SearchHit {
            title: title.into(),
            url: url.into(),
            snippet: String::new(),
        }
    }

    // 测试：解析必应搜索 fixture
    #[test]
    fn parses_bing_fixture() {
        // include_str! 宏在编译时嵌入文件内容
        let hits = take_with_url(parse_bing(include_str!("../tests/fixtures/bing.html")), 100);
        assert_eq!(hits.len(), 10);
        assert_eq!(
            collapse_whitespace(&hits[0].title),
            "Models & Pricing | DeepSeek API Docs"
        );
        assert_eq!(
            hits[0].url,
            "https://api-docs.deepseek.com/quick_start/pricing/?tool=deepseek"
        );
        assert!(!hits[0].snippet.is_empty());
    }

    // 测试：解析 360 搜索 fixture
    #[test]
    fn parses_so_fixture() {
        let hits = take_with_url(parse_so(include_str!("../tests/fixtures/so.html")), 100);
        assert_eq!(hits.len(), 6);
        assert_eq!(
            collapse_whitespace(&hits[0].title),
            "Download Python | Python.org"
        );
        assert_eq!(hits[0].url, "https://www.python.org/getit/");
    }

    // 测试：解析 DuckDuckGo 并清理重定向 URL
    #[test]
    fn parses_ddg_and_cleans_redirect_url() {
        let page = r#"<html><body>
        <a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2F&amp;rut=x">Example <b>Title</b></a>
        <a class="result__snippet">Some snippet</a>
        </body></html>"#;
        let hits = parse_ddg(page);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Example Title");
        assert_eq!(hits[0].url, "https://example.com/");
        assert_eq!(hits[0].snippet, "Some snippet");
    }

    // 测试：RRF 融合优先共享结果
    #[test]
    fn rrf_fusion_prefers_shared_results() {
        let engine_a = vec![hit("A", "https://a.com/"), hit("B", "https://b.com/")];
        let engine_b = vec![hit("B", "https://b.com/#frag"), hit("C", "https://c.com/")];
        let merged = merge_results(vec![engine_a, engine_b], 3);
        assert_eq!(merged.len(), 3);
        // b.com 在两个引擎中都出现，RRF 分数最高，排第一
        assert_eq!(merged[0].url, "https://b.com/");
    }

    // 测试：查找 meta refresh 重定向
    #[test]
    fn finds_meta_refresh_redirect() {
        let page = r#"<meta http-equiv="refresh" content="0;url=https://example.com/x?a=1&amp;b=2">"#;
        assert_eq!(
            find_redirect(page).as_deref(),
            Some("https://example.com/x?a=1&b=2")
        );
    }

    // 测试：查找 JS 重定向
    #[test]
    fn finds_js_redirect() {
        let page = r#"<script>location.replace("https://example.com/y");</script>"#;
        assert_eq!(
            find_redirect(page).as_deref(),
            Some("https://example.com/y")
        );
        assert_eq!(find_redirect("<p>plain</p>"), None);
    }

    // 测试：HTML 转文本跳过脚本和块级元素
    #[test]
    fn html_to_text_skips_scripts_and_breaks_blocks() {
        let page = "<html><head><title>t</title></head><body><script>var x=1;</script>\
                    <p>Hello   world</p><div>second</div></body></html>";
        let text = html_to_text(page);
        assert!(text.contains("Hello world"));
        assert!(text.contains("second"));
        assert!(!text.contains("var x")); // 脚本内容应被跳过
        assert!(!text.contains('t'));     // head 中的 title 应被跳过
    }
}
