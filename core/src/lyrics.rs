use crate::{bili::{BiliSession, network}, error::Error, ffi, input::is_bvid};
use reqwest::{Client, Url};
use serde_json::Value;
use std::time::Duration;

pub async fn subtitles(account: &BiliSession, bvid: &str, cid: u64) -> Result<ffi::Subtitles, Error> {
    if !is_bvid(bvid) || cid == 0 { return Err(Error::InvalidInput); }
    let data = match account.api("/x/player/wbi/v2", &[("bvid", bvid), ("cid", &cid.to_string())]).await {
        Err(Error::Platform(-101, _)) => return Ok(unavailable(true)),
        other => other?,
    };
    let Some((url, language)) = preferred_track(&data) else {
        return Ok(unavailable(data["need_login_subtitle"].as_bool() == Some(true)));
    };
    let cdn = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build().map_err(network)?;
    // 字幕 CDN 无需账号 Cookie，使用独立客户端并禁止跟随跳转。
    let mut response = cdn.get(url).send().await
        .and_then(reqwest::Response::error_for_status).map_err(network)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if bytes.len() + chunk.len() > 16 * 1024 * 1024 {
            return Err(Error::Network("字幕文件超出大小限制".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    let body: Value = serde_json::from_slice(&bytes)
        .map_err(|_| Error::Network("字幕内容格式异常".into()))?;
    let lines = parse_cues(&body);
    let status = if lines.is_empty() { "此分 P 没有有效字幕" }
        else if language.starts_with("ai-") { "B 站 AI 字幕" } else { "B 站 CC 字幕" };
    Ok(ffi::Subtitles { status: status.into(), language: language.into(), needs_login: false, lines })
}

// 平台客户端已把 LRC 规范化成 [mm:ss.mmm]，一行可能对应多个时间点。
// 保留空白时间点作为上句的结束标记，以便间奏时清空桌面歌词。
fn timed_text(raw: &str) -> std::collections::BTreeMap<u64, String> {
    let mut cues = std::collections::BTreeMap::<u64, String>::new();
    for line in raw.lines() {
        let mut text = line.trim();
        let mut starts = Vec::new();
        while let Some((tag, rest)) = text.strip_prefix('[').and_then(|s| s.split_once(']')) {
            let Some((minutes, seconds)) = tag.split_once(':') else { break };
            let Some((seconds, fraction)) = seconds.split_once('.') else { break };
            let (Ok(m), Ok(s), Ok(ms)) = (minutes.parse::<u64>(), seconds.parse::<u64>(), fraction.parse::<u64>()) else { break };
            if m >= 100 || s >= 60 || fraction.len() != 3 { break; }
            starts.push((m * 60 + s) * 1000 + ms);
            text = rest.trim_start();
        }
        if starts.is_empty() { continue; }
        let decoded = html_escape::decode_html_entities(text);
        let text = decoded.trim();
        for start in starts {
            let value = cues.entry(start).or_default();
            if !text.is_empty() && !value.lines().any(|existing| existing == text) {
                if !value.is_empty() { value.push('\n'); }
                value.push_str(text);
            }
        }
    }
    cues
}

fn parse_lrc(raw: &str, translation: &str) -> Vec<crate::provider::LyricLine> {
    let mut original = timed_text(raw).into_iter().peekable();
    let mut translations = timed_text(translation);
    let mut lines = Vec::new();
    while let Some((start_ms, text)) = original.next() {
        if text.is_empty() || matches!(text.as_str(), "纯音乐，请欣赏" | "纯音乐，请欣赏。" | "此歌曲为纯音乐，请欣赏") { continue; }
        let translation = translations.remove(&start_ms).filter(|v| !v.is_empty() && *v != text);
        lines.push(crate::provider::LyricLine {
            start_ms, end_ms: original.peek().map(|v| v.0), text, translation,
        });
    }
    lines
}

pub(crate) fn music_document(raw: &str, translation: &str) -> ffi::Subtitles {
    let lines: Vec<_> = parse_lrc(raw, translation).into_iter().map(|v| ffi::LyricLine {
        ms: v.start_ms, end_ms: v.end_ms.unwrap_or(u32::MAX as u64),
        text: v.text, translation: v.translation.unwrap_or_default(),
    }).collect();
    let status = if lines.is_empty() { "当前版本暂无同步歌词" } else { "同步歌词" };
    ffi::Subtitles { status: status.into(), language: String::new(), needs_login: false, lines }
}

#[cfg(test)]
mod music_tests {
    use super::*;

    #[test]
    fn lrc_orders_repeats_aligns_translation_and_preserves_breaks() {
        let rows = parse_lrc("[ti:fixture]\n[00:03.000][00:01.020]one &amp; two\n[00:02.000]\n[00:04.500]end",
                             "[00:01.020]一二\n[00:03.000]一二\n[00:04.410]不匹配");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].start_ms, 1020);
        assert_eq!(rows[0].end_ms, Some(2000));
        assert_eq!(rows[1].text, "one & two");
        assert_eq!(rows[1].translation.as_deref(), Some("一二"));
        assert_eq!(rows[1].end_ms, Some(4500));
        assert_eq!(rows[2].translation, None);
        assert_eq!(rows[2].end_ms, None);
    }

    #[test]
    fn ignores_invalid_tags_and_does_not_duplicate_identical_lines() {
        let rows = parse_lrc("[00:63.000]bad\n[bad]\n[00:00.000]first\n[00:00.000]first\n[00:00.000]second", "");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "first\nsecond");
        assert!(parse_lrc("[00:00.000]纯音乐，请欣赏", "").is_empty());
        assert!(parse_lrc("", "[00:00.000]无原文").is_empty());
    }
}

fn unavailable(needs_login: bool) -> ffi::Subtitles {
    let status = if needs_login { "B 站要求登录后查看此分 P 的字幕" } else { "此分 P 没有可用字幕" };
    ffi::Subtitles { status: status.into(), language: String::new(), needs_login, lines: Vec::new() }
}

fn preferred_track(data: &Value) -> Option<(Url, &str)> {
    data["subtitle"]["subtitles"].as_array()?.iter().filter_map(|track| {
        let raw = track["subtitle_url"].as_str()?;
        let url = if raw.starts_with("//") { Url::parse(&format!("https:{raw}")) } else { Url::parse(raw) }.ok()?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some()
            || url.port_or_known_default() != Some(443)
            || !url.host_str().is_some_and(|host| host.ends_with(".hdslb.com") || host.ends_with(".bilibili.com")) {
            return None;
        }
        let language = track["lan"].as_str()?;
        let rank = match language {
            "ai-zh" => 0,
            _ if language.starts_with("ai-") => 1,
            "zh-CN" | "zh-TW" => 2,
            _ => 3,
        };
        Some((rank, url, language))
    }).min_by_key(|(rank, _, _)| *rank).map(|(_, url, language)| (url, language))
}

// Only remove paired music markers. Standalone cues and punctuation carry meaning.
fn caption_text(raw: &str) -> &str {
    let text = raw.trim();
    let mut inner = text;
    while let Some(note @ ('♩' | '♪' | '♫' | '♬' | '🎵' | '🎶')) = inner.chars().next() {
        let rest = inner[note.len_utf8()..].trim_start_matches('\u{fe0f}');
        let Some(body) = rest.trim_end_matches('\u{fe0f}').strip_suffix(note) else {
            break;
        };
        inner = body.trim();
    }
    if inner.is_empty() { text } else { inner }
}

fn parse_cues(body: &Value) -> Vec<ffi::LyricLine> {
    let mut lines: Vec<_> = body["body"].as_array().into_iter().flatten().filter_map(|row| {
        let start = row["from"].as_f64()?;
        let end = row["to"].as_f64()?;
        let text = caption_text(row["content"].as_str()?);
        ((0.0..=31_536_000.0).contains(&start) && (start..=31_536_000.0).contains(&end)
            && end > start && !text.is_empty()).then(|| ffi::LyricLine {
                ms: (start * 1000.0).round() as u64,
                end_ms: (end * 1000.0).round() as u64,
                text: text.into(), translation: String::new(),
            })
    }).collect();
    lines.sort_by_key(|line| line.ms);
    lines
}

#[cfg(test)]
mod tests {
    #[test]
    fn chooses_ai_first_and_rejects_foreign_cdn() {
        let data = serde_json::json!({"subtitle":{"subtitles":[
            {"lan":"ai-zh", "subtitle_url":"//cdn.example.test/user.json"},
            {"lan":"zh-CN", "subtitle_url":"//aisubtitle.hdslb.com/cc.json"},
            {"lan":"ai-ja", "subtitle_url":"//aisubtitle.hdslb.com/ai.json"}
        ]}});
        let (url, language) = super::preferred_track(&data).unwrap();
        assert_eq!(language, "ai-ja");
        assert_eq!(url.path(), "/ai.json");
    }

    #[test]
    fn removes_only_paired_music_markers() {
        for (input, expected) in [
            (" ♪ 后来 ♪ ", "后来"), ("♫♫ 歌词 ♫♫", "歌词"),
            ("🎶️ 《后来》 🎶️", "《后来》"), ("前♪后", "前♪后"),
            ("♪ ♪", "♪ ♪"), ("♪ 开头", "♪ 开头"), ("（和声）", "（和声）"),
            ("[间奏]", "[间奏]"), ("♪ 歌词 ♫", "♪ 歌词 ♫"),
        ] {
            assert_eq!(super::caption_text(input), expected);
        }
    }

    #[test]
    fn cues_keep_actual_start_and_end_times() {
        let body = serde_json::json!({"body":[{"from":3.2,"to":4.5,"content":"乙"},
            {"from":-1,"to":1,"content":"bad"},{"from":1.25,"to":2.0,"content":" 甲 "}]});
        let lines = super::parse_cues(&body);
        assert_eq!(lines.iter().map(|row| (row.ms,row.end_ms,row.text.as_str())).collect::<Vec<_>>(),
            vec![(1250, 2000, "甲"), (3200, 4500, "乙")]);
    }
}
