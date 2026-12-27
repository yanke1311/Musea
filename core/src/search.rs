//! Public Bilibili video search; audio is resolved only when a result is played.
use crate::{error::Error, input::is_bvid, source};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use std::time::Duration;

pub struct Page {
    pub items: Vec<Item>,
    pub has_more: bool,
}

pub struct Item {
    pub bvid: String,
    pub title: String,
    pub author: String,
    pub cover: String,
    pub duration: String,
}

#[derive(Deserialize)]
struct Response {
    code: i32,
    #[serde(default)]
    message: String,
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(rename = "numPages", default)]
    pages: u32,
    result: Option<Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
struct RawItem {
    bvid: String,
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    pic: String,
    #[serde(default)]
    duration: String,
}

pub fn client() -> Result<Client, Error> {
    Client::builder()
        .user_agent("Musea/0.1")
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| Error::Internal(e.to_string()))
}

pub async fn fetch(
    client: &Client,
    initialized: &mut bool,
    keyword: &str,
    page: u32,
) -> Result<Page, Error> {
    let keyword = keyword.trim();
    if keyword.is_empty() || keyword.chars().count() > 100 || page == 0 {
        return Err(Error::Internal(
            "请输入 1–100 字的搜索关键词，并使用有效页码".into(),
        ));
    }
    if !*initialized {
        checked(client.get(source::REFERER).send().await)?;
        *initialized = true;
    }
    let response = checked(
        client
            .get(format!("{}/x/web-interface/search/type", source::API))
            .header(reqwest::header::REFERER, source::REFERER)
            .query(&[
                ("search_type", "video"),
                ("keyword", keyword),
                ("page", &page.to_string()),
            ])
            .send()
            .await,
    )?;
    let json = response
        .text()
        .await
        .map_err(|e| Error::Network(e.without_url().to_string()))?;
    parse(&json, page)
}

pub(crate) fn checked(result: Result<reqwest::Response, reqwest::Error>) -> Result<reqwest::Response, Error> {
    let response = result.map_err(|e| Error::Network(e.without_url().to_string()))?;
    match response.status() {
        StatusCode::PRECONDITION_FAILED | StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN => {
            Err(Error::Platform(
                i32::from(response.status().as_u16()),
                "搜索请求暂未获站点接受，请稍后再试".into(),
            ))
        }
        status if !status.is_success() => Err(Error::Network(format!("HTTP {status}"))),
        _ => Ok(response),
    }
}

pub(crate) fn parse(json: &str, page: u32) -> Result<Page, Error> {
    let response: Response = serde_json::from_str(json)
        .map_err(|_| Error::Network("B 站返回了无法识别的搜索结果".into()))?;
    if response.code != 0 {
        return Err(Error::Platform(response.code, response.message));
    }
    let data = response.data.ok_or(Error::NoData)?;
    let items = data
        .result
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| serde_json::from_value::<RawItem>(value).ok())
        .filter(|item| is_bvid(&item.bvid))
        .map(|item| Item {
            bvid: item.bvid,
            title: html_escape::decode_html_entities(
                &item
                    .title
                    .replace("<em class=\"keyword\">", "")
                    .replace("</em>", ""),
            )
            .into_owned(),
            author: item.author,
            cover: cover_url(&item.pic),
            duration: normalize_duration(&item.duration),
        })
        .collect();
    Ok(Page {
        items,
        has_more: page < data.pages,
    })
}

fn normalize_duration(raw: &str) -> String {
    let fields: Vec<_> = raw.split(':').collect();
    if !(2..=3).contains(&fields.len()) {
        return raw.to_owned();
    }
    fields
        .into_iter()
        .try_fold(0_u64, |total, field| {
            total.checked_mul(60)?.checked_add(field.parse().ok()?)
        })
        .map(format_duration)
        .unwrap_or_else(|| raw.to_owned())
}

pub fn format_duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(crate) fn cover_url(input: &str) -> String {
    let candidate = if input.starts_with("//") {
        format!("https:{input}")
    } else {
        input.to_owned()
    };
    let Ok(mut url) = Url::parse(&candidate) else {
        return String::new();
    };
    if !matches!(url.scheme(), "https" | "http")
        || !url
            .host_str()
            .is_some_and(|host| host.ends_with(".hdslb.com"))
    {
        return String::new();
    }
    let _ = url.set_scheme("https");
    url.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_video_rows_and_page_boundary() {
        let json = r#"{"code":0,"data":{"numPages":2,"result":[{"bvid":"BV1na4y1V7so","title":"<em class=\"keyword\">歌</em> &amp; 词","author":"UP","pic":"//i0.hdslb.com/a.jpg","duration":"162:2"},{"title":"杂项"}]}}"#;
        let first = parse(json, 1).unwrap();
        assert!(first.has_more);
        assert_eq!(first.items.len(), 1);
        assert_eq!(first.items[0].title, "歌 & 词");
        assert_eq!(first.items[0].cover, "https://i0.hdslb.com/a.jpg");
        assert_eq!(first.items[0].duration, "2:42:02");
        assert!(!parse(json, 2).unwrap().has_more);
    }

    #[test]
    fn distinguishes_empty_and_platform_error() {
        assert!(
            parse(r#"{"code":0,"data":{"result":null}}"#, 1)
                .unwrap()
                .items
                .is_empty()
        );
        assert!(matches!(
            parse(r#"{"code":-412,"message":"限流"}"#, 1),
            Err(Error::Platform(-412, _))
        ));
    }
}
