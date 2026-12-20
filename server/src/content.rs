//! 帖子内容处理：输入规范、摘要生成与 Markdown 安全渲染。
//!
//! 数据库只保存 Markdown 源文；`content_html` 每次读取详情时按当前清洗规则
//! 实时生成，因此以后收紧或修复规则不需要回填历史内容。
//!
//! 安全边界：
//! - 禁用原始 HTML：Markdown 解析出的 HTML 事件按普通文本转义显示；
//! - 链接只允许 `http` / `https` / `mailto`，并统一补 `rel="noopener noreferrer nofollow"`；
//! - 图片只允许 `http` / `https`，统一补 `loading="lazy"` 与 `referrerpolicy="no-referrer"`；
//! - 相对 URL、`javascript:`、`data:` 等全部拒绝；
//! - 清洗由 `ammonia` 按 HTML5 解析后重新序列化，不依赖字符串替换。

use std::borrow::Cow;
use std::collections::HashSet;

use pulldown_cmark::{html, Event, Options, Parser, TagEnd};

use crate::error::{ApiError, ApiResult};

/// 摘要最大字符数（不含截断省略号）。
pub const EXCERPT_MAX_CHARS: usize = 160;

/// 帖子与评论共用的 Markdown 解析选项。
///
/// 不启用脚注：脚注会生成相对锚点链接，而链接策略拒绝所有非白名单协议与相对地址。
fn markdown_options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// 规范化单段用户文本：拒绝 NUL、换行统一为 LF、去除首尾空白并检查字符数。
///
/// `min_chars = 0` 时允许空字符串（用于可选描述等字段）。
pub fn normalize_text(
    raw: &str,
    field: &str,
    min_chars: usize,
    max_chars: usize,
) -> ApiResult<String> {
    if raw.contains('\0') {
        return Err(ApiError::bad_request(format!("{field}不能包含空字符")));
    }
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    let count = trimmed.chars().count();
    if count < min_chars {
        return Err(ApiError::bad_request(if min_chars <= 1 {
            format!("{field}不能为空")
        } else {
            format!("{field}至少需要 {min_chars} 个字符")
        }));
    }
    if count > max_chars {
        return Err(ApiError::bad_request(format!(
            "{field}不能超过 {max_chars} 个字符"
        )));
    }
    Ok(trimmed.to_string())
}

/// 校验可选文本：值为空或全空白时返回 `None`，否则走 `normalize_text`。
pub fn normalize_optional_text(
    raw: Option<&str>,
    field: &str,
    max_chars: usize,
) -> ApiResult<Option<String>> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let normalized = normalize_text(value, field, 0, max_chars)?;
    if normalized.is_empty() {
        Ok(None)
    } else {
        Ok(Some(normalized))
    }
}

/// 从 Markdown 源文提取约 160 字的纯文本摘要，供列表与首页使用。
pub fn build_excerpt(markdown: &str) -> String {
    let mut raw = String::new();
    for event in Parser::new_ext(markdown, markdown_options()) {
        match event {
            Event::Text(text) | Event::Code(text) => raw.push_str(&text),
            Event::SoftBreak | Event::HardBreak => raw.push(' '),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock
                | TagEnd::Item
                | TagEnd::TableRow
                | TagEnd::TableCell,
            ) => raw.push(' '),
            // 原始 HTML 不进入摘要，避免把标签源码当正文。
            Event::Html(_) | Event::InlineHtml(_) => {}
            _ => {}
        }
    }

    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= EXCERPT_MAX_CHARS {
        return collapsed;
    }
    let mut excerpt: String = collapsed.chars().take(EXCERPT_MAX_CHARS).collect();
    excerpt.push('…');
    excerpt
}

/// 验证链接 URL：只接受绝对 `http` / `https`（以及链接场景的 `mailto`）。
fn url_allowed(value: &str, allow_mailto: bool) -> bool {
    match url::Url::parse(value) {
        Ok(parsed) => match parsed.scheme() {
            "http" | "https" => true,
            "mailto" => allow_mailto,
            _ => false,
        },
        Err(_) => false,
    }
}

fn sanitizer() -> ammonia::Builder<'static> {
    let mut builder = ammonia::Builder::default();
    builder
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        // 拒绝相对 URL：链接只允许明确列出的协议，图片只允许 http/https。
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(Some("noopener noreferrer nofollow"))
        .set_tag_attribute_value("img", "loading", "lazy")
        .set_tag_attribute_value("img", "referrerpolicy", "no-referrer")
        .attribute_filter(|element, attribute, value| {
            let allowed = match (element, attribute) {
                ("a", "href") => url_allowed(value, true),
                ("img", "src") => url_allowed(value, false),
                _ => true,
            };
            if allowed {
                Some(Cow::Borrowed(value))
            } else {
                None
            }
        });
    builder
}

/// 把 Markdown 渲染为经过清洗的 HTML。
pub fn render_markdown(markdown: &str) -> String {
    let parser = Parser::new_ext(markdown, markdown_options()).map(|event| match event {
        // 禁原始 HTML：把标签源码转为文本事件，后续会被 HTML 转义显示。
        Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
        other => other,
    });
    let mut rendered = String::with_capacity(markdown.len() + 64);
    html::push_html(&mut rendered, parser);
    sanitizer().clean(&rendered).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_text_rejects_nul_and_normalizes_newlines() {
        assert!(normalize_text("a\0b", "正文", 1, 10).is_err());
        let value = normalize_text("  第一行\r\n第二行\r第三行  ", "正文", 1, 50).unwrap();
        assert_eq!(value, "第一行\n第二行\n第三行");
        assert_eq!(
            normalize_text("   ", "正文", 1, 10).unwrap_err().status,
            axum::http::StatusCode::BAD_REQUEST
        );
        assert_eq!(
            normalize_optional_text(Some("   "), "备注", 10).unwrap(),
            None
        );
        assert_eq!(
            normalize_optional_text(Some(" 说明 "), "备注", 10).unwrap(),
            Some("说明".to_string())
        );
    }

    #[test]
    fn normalize_text_counts_unicode_chars_not_bytes() {
        let text = "星".repeat(120);
        assert!(normalize_text(&text, "标题", 1, 120).is_ok());
        assert!(normalize_text(&format!("{text}星"), "标题", 1, 120).is_err());
    }

    #[test]
    fn excerpt_is_plain_text_and_bounded() {
        let excerpt = build_excerpt("# 标题\n\n**加粗** 与 [链接](https://example.com)\n\n第二段");
        assert!(!excerpt.contains('#'));
        assert!(!excerpt.contains('*'));
        assert!(!excerpt.contains("https://"));
        assert!(excerpt.contains("标题"));
        assert!(excerpt.contains("加粗"));
        assert!(excerpt.contains("链接"));
        assert!(excerpt.contains("第二段"));

        let long = "星".repeat(200);
        let excerpt = build_excerpt(&long);
        assert_eq!(excerpt.chars().count(), EXCERPT_MAX_CHARS + 1);
        assert!(excerpt.ends_with('…'));
    }

    #[test]
    fn markdown_basic_elements_render() {
        let html = render_markdown("# 标题\n\n**粗体** 与 `代码`\n\n- 项目一\n- 项目二");
        assert!(html.contains("<h1>标题</h1>"));
        assert!(html.contains("<strong>粗体</strong>"));
        assert!(html.contains("<code>代码</code>"));
        assert!(html.contains("<li>项目一</li>"));
    }

    #[test]
    fn raw_html_is_disabled() {
        let html = render_markdown(
            "<script>alert('xss')</script>\n\n<div onclick=\"evil()\">块</div>\n\n<span onmouseover=x>行内</span>",
        );
        assert!(!html.contains("<script"));
        assert!(!html.contains("<div"));
        assert!(!html.contains("<span"));
        // 原始 HTML 只能作为转义文本显示，不会成为真实标签或属性。
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("<div onclick"));
        assert!(!html.contains("<span onmouseover"));
        assert!(html.contains("&lt;div"));
    }

    #[test]
    fn links_only_allow_safe_schemes_and_get_rel() {
        let html = render_markdown(
            "[安全](https://example.com/a?x=1) [邮件](mailto:hi@example.com) \
             [脚本](javascript:alert(1)) [数据](data:text/html,hi) [相对](/posts/1)",
        );
        assert!(html.contains("href=\"https://example.com/a?x=1\""));
        assert!(html.contains("href=\"mailto:hi@example.com\""));
        assert!(html.contains("rel=\"noopener noreferrer nofollow\""));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("data:text/html"));
        assert!(!html.contains("/posts/1"));
    }

    #[test]
    fn images_only_allow_http_and_add_privacy_attributes() {
        let html = render_markdown(
            "![图](https://cdn.example.com/a.png) ![坏](mailto:x@example.com) ![坏2](javascript:alert(1))",
        );
        assert!(html.contains("src=\"https://cdn.example.com/a.png\""));
        assert!(html.contains("loading=\"lazy\""));
        assert!(html.contains("referrerpolicy=\"no-referrer\""));
        assert!(!html.contains("mailto:"));
        assert!(!html.contains("javascript:"));
    }
}
