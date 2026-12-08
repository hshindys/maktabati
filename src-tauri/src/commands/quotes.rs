//! Quotes — the IPC surface for passages lifted from books (الاقتباسات).
//!
//! One command per [`repo::quote`] function. Thin async shells like every other command in
//! [`crate::commands`]: clone the `Arc<Db>`, run the repo call on the blocking pool (ADR-0010),
//! map the error at the boundary.

use std::sync::Arc;

use tauri::State;

use maktabati_domain::{Quote, QuoteInput};
use maktabati_storage::repo;

use super::blocking;
use crate::error::{AppErrorDto, CmdResult};
use crate::state::AppState;

/// Create a quote on a book.
///
/// # Errors
///
/// [`AppErrorDto`](crate::error::AppErrorDto) when the book does not exist, the input fails
/// validation, or the write fails.
#[specta::specta]
#[tauri::command]
pub async fn quote_create(
    state: State<'_, AppState>,
    book_id: String,
    input: QuoteInput,
) -> CmdResult<Quote> {
    let db = Arc::clone(&state.db);
    blocking(db, move |db| repo::quote::create(db, &book_id, input)).await
}

/// List a book's quotes, newest first.
///
/// # Errors
///
/// [`AppErrorDto`](crate::error::AppErrorDto) when the query fails.
#[specta::specta]
#[tauri::command]
pub async fn quote_list(state: State<'_, AppState>, book_id: String) -> CmdResult<Vec<Quote>> {
    let db = Arc::clone(&state.db);
    blocking(db, move |db| repo::quote::list(db, &book_id)).await
}

/// List every quote in the library with the owning book's title and first author.
///
/// # Errors
///
/// [`AppErrorDto`](crate::error::AppErrorDto) when the query fails.
#[specta::specta]
#[tauri::command]
pub async fn quote_list_all(
    state: State<'_, AppState>,
) -> CmdResult<Vec<repo::quote::QuoteWithBook>> {
    let db = Arc::clone(&state.db);
    blocking(db, repo::quote::list_all).await
}

/// Edit a quote.
///
/// # Errors
///
/// [`AppErrorDto`](crate::error::AppErrorDto) when the id is unknown, validation fails, or the
/// write fails.
#[specta::specta]
#[tauri::command]
pub async fn quote_update(
    state: State<'_, AppState>,
    id: String,
    input: QuoteInput,
) -> CmdResult<Quote> {
    let db = Arc::clone(&state.db);
    blocking(db, move |db| repo::quote::update(db, &id, input)).await
}

/// Delete a quote.
///
/// # Errors
///
/// [`AppErrorDto`](crate::error::AppErrorDto) when the id is unknown or the write fails.
#[specta::specta]
#[tauri::command]
pub async fn quote_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let db = Arc::clone(&state.db);
    blocking(db, move |db| repo::quote::delete(db, &id)).await
}

/// One quote candidate fetched from an external source for the editor.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct QuoteCandidateDto {
    pub text: String,
    /// Provider + language, e.g. `wikiquote_ar`.
    pub source: String,
    pub page_title: String,
}

fn quote_network(detail: String) -> AppErrorDto {
    AppErrorDto::new("quote.network", detail).with_i18n_key("error.cover.network")
}

fn push_candidate(
    out: &mut Vec<QuoteCandidateDto>,
    text: &str,
    source: &str,
    page_title: &str,
) {
    let text: String = text.chars().take(1000).collect();
    let key: String = text.chars().take(60).collect::<String>().to_lowercase();
    if key.trim().len() < 40 {
        return;
    }
    if out.iter().any(|c| {
        c.text.chars().take(60).collect::<String>().to_lowercase() == key
    }) {
        return;
    }
    out.push(QuoteCandidateDto {
        text: text.trim().to_string(),
        source: source.to_string(),
        page_title: page_title.to_string(),
    });
}

/// Strip HTML tags and decode the common entities in a MediaWiki snippet.
fn strip_snippet_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            for skipped in chars.by_ref() {
                if skipped == '>' {
                    break;
                }
            }
        } else if c == '&' {
            let mut entity = String::new();
            for e in chars.by_ref() {
                if e == ';' {
                    break;
                }
                entity.push(e);
            }
            match entity.as_str() {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ => {
                    let decoded = entity
                        .strip_prefix("#x")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| {
                            entity
                                .strip_prefix('#')
                                .and_then(|d| d.parse::<u32>().ok())
                        })
                        .and_then(char::from_u32);
                    match decoded {
                        Some(ch) => out.push(ch),
                        None => {
                            out.push('&');
                            out.push_str(&entity);
                            out.push(';');
                        }
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Wikiquote extracts for a query (author or title): quotations are the
/// plain-text lines of each matched page. Returns whether the source answered.
async fn fetch_wikiquote_candidates(
    client: &reqwest::Client,
    lang: &str,
    query: &str,
    source: &str,
    out: &mut Vec<QuoteCandidateDto>,
) -> bool {
    let Ok(response) = client
        .get(format!("https://{lang}.wikiquote.org/w/api.php"))
        .query(&[
            ("action", "query"),
            ("generator", "search"),
            ("gsrsearch", query),
            ("gsrlimit", "3"),
            ("prop", "extracts"),
            ("explaintext", "1"),
            ("exlimit", "max"),
            ("format", "json"),
            ("formatversion", "2"),
        ])
        .send()
        .await
    else {
        return false;
    };
    if response.status() != reqwest::StatusCode::OK {
        return false;
    }
    let Ok(payload) = response.json::<serde_json::Value>().await else {
        return false;
    };
    let Some(pages) = payload.pointer("/query/pages").and_then(|p| p.as_object()) else {
        return false;
    };
    let mut answered = false;
    for page in pages.values() {
        answered = true;
        let title = page.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let Some(extract) = page.get("extract").and_then(|v| v.as_str()) else {
            continue;
        };
        for line in extract.lines() {
            let line = line.trim();
            if line.chars().count() >= 40 && !line.starts_with('=') && line != title {
                push_candidate(out, line, source, title);
                if out.len() >= 12 {
                    return true;
                }
            }
        }
    }
    answered
}

/// Wikisource search snippets for a query. Returns whether the source answered.
async fn fetch_wikisource_candidates(
    client: &reqwest::Client,
    lang: &str,
    query: &str,
    source: &str,
    out: &mut Vec<QuoteCandidateDto>,
) -> bool {
    let Ok(response) = client
        .get(format!("https://{lang}.wikisource.org/w/api.php"))
        .query(&[
            ("action", "query"),
            ("list", "search"),
            ("srsearch", query),
            ("srlimit", "3"),
            ("srprop", "snippet"),
            ("format", "json"),
            ("formatversion", "2"),
        ])
        .send()
        .await
    else {
        return false;
    };
    if response.status() != reqwest::StatusCode::OK {
        return false;
    }
    let Ok(payload) = response.json::<serde_json::Value>().await else {
        return false;
    };
    let Some(hits) = payload
        .pointer("/query/search")
        .and_then(|v| v.as_array())
    else {
        return false;
    };
    for hit in hits {
        let title = hit.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let Some(snippet) = hit.get("snippet").and_then(|v| v.as_str()) else {
            continue;
        };
        let text = strip_snippet_html(snippet);
        push_candidate(out, text.trim(), source, title);
        if out.len() >= 12 {
            break;
        }
    }
    true
}


/// Parse Goodreads search-result HTML into candidates (pure, testable).
/// Each result lives in a `quoteText` block; inner markup is stripped.
fn parse_goodreads_quotes(html: &str, out: &mut Vec<QuoteCandidateDto>) {
    let mut rest = html;
    while let Some(idx) = rest.find("quoteText") {
        rest = &rest[idx..];
        let Some(start) = rest.find('>') else { break };
        let seg = &rest[start + 1..];
        let Some(end) = seg.find("</div>") else { break };
        let text = strip_snippet_html(&seg[..end]);
        push_candidate(out, text.trim(), "goodreads", "");
        rest = &seg[end..];
        if out.len() >= 12 {
            break;
        }
    }
}

/// Fetch quote candidates from Goodreads search results for `query`.
/// Returns whether the source answered at all (HTTP 200 + HTML read).
async fn fetch_goodreads_candidates(
    client: &reqwest::Client,
    query: &str,
    out: &mut Vec<QuoteCandidateDto>,
) -> bool {
    let response = match client
        .get("https://www.goodreads.com/quotes/search")
        .header(
            "User-Agent",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124 Safari/537.36",
        )
        .query(&[("q", query)])
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return false,
    };
    if response.status() != reqwest::StatusCode::OK {
        return false;
    }
    let Ok(html) = response.text().await else {
        return false;
    };
    parse_goodreads_quotes(&html, out);
    true
}

/// Parse a Quotable `/quotes?author=` payload into candidates (pure).
fn parse_quotable_quotes(payload: &serde_json::Value, out: &mut Vec<QuoteCandidateDto>) {
    let Some(results) = payload.pointer("/results").and_then(|v| v.as_array()) else {
        return;
    };
    for item in results {
        let Some(content) = item.get("content").and_then(|v| v.as_str()) else {
            continue;
        };
        let author = item
            .get("author")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        push_candidate(out, content, "quotable", author);
        if out.len() >= 12 {
            break;
        }
    }
}

/// Fetch candidates from the Quotable API by author name.
/// Returns whether the source answered at all.
async fn fetch_quotable_candidates(
    client: &reqwest::Client,
    author: &str,
    out: &mut Vec<QuoteCandidateDto>,
) -> bool {
    let Ok(response) = client
        .get("https://api.quotable.io/quotes")
        .query(&[("author", author), ("limit", "5")])
        .send()
        .await
    else {
        return false;
    };
    if response.status() != reqwest::StatusCode::OK {
        return false;
    }
    let Ok(payload) = response.json::<serde_json::Value>().await else {
        return false;
    };
    parse_quotable_quotes(&payload, out);
    true
}

/// Fetch quote candidates for a book from Wikiquote and Wikisource
/// (Arabic + English): author-narrowed queries first, title-only as the
/// recall pass. Source transport failures are tolerated per source; an
/// error surfaces only when every source failed to answer.
#[specta::specta]
#[tauri::command]
pub async fn quote_fetch_candidates(
    state: State<'_, AppState>,
    book_id: String,
) -> CmdResult<Vec<QuoteCandidateDto>> {
    let db = Arc::clone(&state.db);
    let id = book_id.clone();
    let book = blocking(db, move |db| repo::book::get(db, &id)).await?;
    let db = Arc::clone(&state.db);
    let id = book_id.clone();
    let author = blocking(db, move |db| repo::book::first_author_name(db, &id))
        .await
        .unwrap_or(None);
    let client = crate::commands::cover::client()
        .ok_or_else(|| quote_network("could not build the HTTP client".to_string()))?;
    let mut out: Vec<QuoteCandidateDto> = Vec::new();
    let mut any_answered = false;
    let queries: Vec<String> = match author.as_deref().map(str::trim) {
        Some(a) if !a.is_empty() => vec![a.to_string(), book.title.clone()],
        _ => vec![book.title.clone()],
    };
    for query in &queries {
        for lang in ["ar", "en"] {
            if fetch_wikiquote_candidates(
                &client,
                lang,
                query,
                &format!("wikiquote_{lang}"),
                &mut out,
            )
            .await
            {
                any_answered = true;
            }
            if fetch_wikisource_candidates(
                &client,
                lang,
                query,
                &format!("wikisource_{lang}"),
                &mut out,
            )
            .await
            {
                any_answered = true;
            }
        }
        if fetch_goodreads_candidates(&client, query, &mut out).await {
            any_answered = true;
        }
        if let Some(author_name) = author.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
            if fetch_quotable_candidates(&client, author_name, &mut out).await {
                any_answered = true;
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    if out.is_empty() && !any_answered {
        return Err(quote_network(
            "every quote source failed to answer".to_string(),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod quote_sources_tests {
    use super::{parse_goodreads_quotes, parse_quotable_quotes, QuoteCandidateDto};

    #[test]
    fn goodreads_parser_extracts_long_quotes_only() {
        let html = r#"<div class="quoteText">&ldquo;This is a sufficiently long quotation used for testing purposes only.&rdquo;</div><div class="quoteText">short</div>"#;
        let mut out: Vec<QuoteCandidateDto> = Vec::new();
        parse_goodreads_quotes(html, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, "goodreads");
        assert!(out[0].text.contains("sufficiently long quotation"));
    }

    #[test]
    fn quotable_parser_maps_results() {
        let payload = serde_json::json!({
            "results": [
                {"content": "A sufficiently long quotation for the quotable parser test case.", "author": "Some Author"},
                {"content": "tiny", "author": "Some Author"}
            ]
        });
        let mut out: Vec<QuoteCandidateDto> = Vec::new();
        parse_quotable_quotes(&payload, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, "quotable");
        assert_eq!(out[0].page_title, "Some Author");
    }
}
