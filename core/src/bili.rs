use crate::{error::Error, ffi, input::is_bvid, source};
use qrcodegen::{QrCode, QrCodeEcc};
use reqwest::{Client, Response, Url, header::{COOKIE, HeaderValue, REFERER}};
use serde_json::Value;
use std::time::Duration;

const PASSPORT: &str = "https://passport.bilibili.com";

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) mod credentials {
    use crate::error::Error;
    use keyring::{Entry, Error::NoEntry};

    fn entry() -> Result<Entry, Error> {
        Entry::new("app.musea.player", "bilibili-session")
            .map_err(|_| Error::Storage("系统凭据库不可用".into()))
    }

    pub fn load() -> Result<Option<String>, Error> {
        match entry()?.get_password() {
            Ok(cookie) => Ok(Some(cookie)),
            Err(NoEntry) => Ok(None),
            Err(_) => Err(Error::Storage("无法读取系统凭据库中的 B 站登录态".into())),
        }
    }

    pub fn save(cookie: &str) -> Result<(), Error> {
        entry()?.set_password(cookie)
            .map_err(|_| Error::Storage("无法保存 B 站登录态到系统凭据库".into()))
    }

    pub fn clear() -> Result<(), Error> {
        match entry()?.delete_credential() {
            Ok(()) | Err(NoEntry) => Ok(()),
            Err(_) => Err(Error::Storage("无法移除 B 站登录态，请解锁系统凭据库后重试".into())),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) mod credentials {
    use crate::error::Error;
    pub fn load() -> Result<Option<String>, Error> { Ok(None) }
    pub fn save(_: &str) -> Result<(), Error> { Err(Error::Storage("当前平台仅支持本次运行登录".into())) }
    pub fn clear() -> Result<(), Error> { Ok(()) }
}

pub struct BiliSession {
    pub(crate) client: Client,
    cookie: Option<HeaderValue>,
    face: String,
    attempt: Option<(u64, String)>,
    confirmed: Option<(u64, HeaderValue, String, String)>,
    comment_video: Option<(String, u64, u64)>,
}

impl BiliSession {
    pub fn new() -> Result<Self, Error> {
        let client = Client::builder()
            .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(8))
            .build()
            .map_err(network)?;
        Ok(Self { client, cookie: None, face: String::new(), attempt: None, confirmed: None, comment_video: None })
    }

    pub async fn api(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, Error> {
        let mut request = self.client.get(format!("{}{path}", source::API))
            .header(REFERER, source::REFERER)
            .query(params);
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie.clone());
        }
        response_data(request.send().await.map_err(network)?).await
    }

    pub async fn generate_login(&mut self, attempt: u64) -> Result<ffi::LoginQr, Error> {
        self.attempt = None;
        self.confirmed = None;
        let response = self.client.get(format!("{PASSPORT}/x/passport-login/web/qrcode/generate"))
            .send().await.map_err(network)?;
        let data = response_data(response).await?;
        let url = data["url"].as_str().ok_or(Error::NoData)?;
        let key = data["qrcode_key"].as_str().filter(|key| !key.is_empty()).ok_or(Error::NoData)?;
        let parsed = Url::parse(url).map_err(|_| Error::Internal("扫码地址无效".into()))?;
        if !matches!(parsed.host_str(), Some("account.bilibili.com" | "passport.bilibili.com"))
            || parsed.scheme() != "https" || parsed.port_or_known_default() != Some(443)
            || !parsed.username().is_empty() || parsed.password().is_some() || url.len() > 700 {
            return Err(Error::Internal("扫码地址无效".into()));
        }
        let qr = QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|_| Error::Internal("无法生成登录二维码".into()))?;
        let size = qr.size();
        let cells = (0..size).flat_map(|y| (0..size).map(move |x| (x, y)))
            .map(|(x, y)| u8::from(qr.get_module(x, y))).collect();
        self.attempt = Some((attempt, key.into()));
        Ok(ffi::LoginQr { size: size as u32, cells })
    }

    pub async fn poll_login(&mut self, attempt: u64) -> Result<String, Error> {
        let Some((id, key)) = &self.attempt else { return Ok("expired".into()); };
        if *id != attempt { return Ok("expired".into()); }
        let response = self.client.get(format!("{PASSPORT}/x/passport-login/web/qrcode/poll"))
            .query(&[("qrcode_key", key)])
            .send().await.map_err(network)?;
        let cookie = response.cookies().find(|c| c.name() == "SESSDATA")
            .and_then(|c| session_header(&format!("SESSDATA={}", c.value())));
        let data = response_data(response).await?;
        match data["code"].as_i64() {
            Some(86101) => Ok("waiting".into()),
            Some(86090) => Ok("scanned".into()),
            Some(86038) => { self.attempt = None; Ok("expired".into()) }
            Some(0) => {
                self.attempt = None;
                let cookie = cookie.ok_or_else(|| Error::Network("扫码确认后未收到 B 站登录态".into()))?;
                let (name, face) = self.account_profile(&cookie).await?
                    .ok_or_else(|| Error::Network("B 站尚未确认登录状态".into()))?;
                self.confirmed = Some((attempt, cookie, name, face));
                Ok("confirmed".into())
            }
            _ => Err(Error::Network("B 站返回了未知的扫码状态，请刷新二维码".into())),
        }
    }

    async fn account_profile(&self, cookie: &HeaderValue) -> Result<Option<(String, String)>, Error> {
        let response = self.client.get(format!("{}/x/web-interface/nav", source::API))
            .header(REFERER, source::REFERER).header(COOKIE, cookie.clone())
            .send().await.map_err(network)?;
        let profile = match response_data(response).await {
            Err(Error::Platform(-101, _)) => return Ok(None),
            other => other?,
        };
        if profile["isLogin"].as_bool() == Some(false) { return Ok(None); }
        let name = profile["uname"].as_str().filter(|name| !name.is_empty() && profile["isLogin"].as_bool() == Some(true))
            .ok_or(Error::NoData)?;
        let face = profile["face"].as_str().unwrap_or_default();
        let face = if face.starts_with("//") { format!("https:{face}") } else { face.to_owned() };
        Ok(Some((name.to_owned(), face)))
    }

    pub fn account_face(&self) -> String { self.face.clone() }

    /// 只读登录态 Cookie，供非会话请求（发现/艺人推荐）注入认证头；
    /// 仅读取内存值，不涉及 keyring 存储逻辑。
    pub fn cookie(&self) -> Option<&HeaderValue> { self.cookie.as_ref() }

    pub async fn restore_login(&mut self) -> Result<String, Error> {
        let Some(saved) = credentials::load()? else { return Ok(String::new()); };
        self.restore_session(&saved).await
    }

    pub async fn restore_session(&mut self, saved: &str) -> Result<String, Error> {
        let cookie = session_header(saved).ok_or_else(|| Error::Storage("已保存的 B 站登录态无效，请重新扫码".into()))?;
        let (name, face) = self.account_profile(&cookie).await?
            .ok_or_else(|| Error::Network("B 站登录已过期，请重新扫码".into()))?;
        self.cookie = Some(cookie);
        self.face = face;
        Ok(name)
    }

    pub fn commit_login(&mut self, attempt: u64) -> Result<ffi::LoginAccount, Error> {
        if self.confirmed.as_ref().is_none_or(|(id, _, _, _)| *id != attempt) {
            return Err(Error::Network("本次扫码已结束，请重新扫码".into()));
        }
        let (_, cookie, name, face) = self.confirmed.take().unwrap();
        let notice = if credentials::save(cookie.to_str().unwrap_or_default()).is_ok() { String::new() }
            else { "已登录，本次运行可用。系统凭据库未能保存登录态。".into() };
        self.cookie = Some(cookie);
        self.face = face.clone();
        Ok(ffi::LoginAccount { name, face, notice })
    }

    pub fn cancel_login(&mut self, attempt: u64) {
        if self.attempt.as_ref().is_some_and(|(id, _)| *id == attempt) { self.attempt = None; }
        if self.confirmed.as_ref().is_some_and(|(id, _, _, _)| *id == attempt) { self.confirmed = None; }
    }

    pub fn sign_out(&mut self) -> Result<(), Error> {
        credentials::clear()?;
        self.attempt = None;
        self.confirmed = None;
        self.cookie = None;
        self.face.clear();
        Ok(())
    }

    pub async fn comments(&mut self, bvid: &str, page: u32, root: u64) -> Result<ffi::CommentPage, Error> {
        if !is_bvid(bvid) || page == 0 { return Err(Error::InvalidInput); }
        let (aid, uploader) = match &self.comment_video {
            Some((video, aid, uploader)) if video == bvid => (*aid, *uploader),
            _ => {
                let data = self.api("/x/web-interface/view", &[("bvid", bvid)]).await?;
                let aid = data["aid"].as_u64().filter(|id| *id != 0).ok_or(Error::NoData)?;
                let uploader = data["owner"]["mid"].as_u64().unwrap_or(0);
                self.comment_video = Some((bvid.into(), aid, uploader));
                (aid, uploader)
            }
        };
        let (aid, number, root_id) = (aid.to_string(), page.to_string(), root.to_string());
        let mut params = vec![("type", "1"), ("oid", aid.as_str()), ("pn", number.as_str()), ("ps", "20")];
        let path = if root == 0 { params.push(("sort", "2")); "/x/v2/reply" }
            else { params.push(("root", root_id.as_str())); "/x/v2/reply/reply" };
        let data = self.api(path, &params).await?;
        let result = comment_page(&data, page, uploader)?;
        if page > 1 && result.items.is_empty() && self.cookie.is_none() {
            return Err(Error::Network("B 站未返回这页评论，扫码登录后可重试".into()));
        }
        Ok(result)
    }
}

fn comment_page(data: &Value, page: u32, uploader: u64) -> Result<ffi::CommentPage, Error> {
    let total = data["page"]["count"].as_u64().ok_or(Error::NoData)?;
    let size = data["page"]["size"].as_u64().filter(|size| *size != 0).unwrap_or(20);
    let raw = data["replies"].as_array();
    let items = raw.into_iter().flatten().filter_map(|row| {
        let id = row["rpid"].as_u64().filter(|id| *id != 0)?;
        let member = &row["member"];
        let author_id = member["mid"].as_u64().or_else(|| member["mid"].as_str()?.parse().ok());
        let text = row["content"]["message"].as_str()?;
        Some(ffi::Comment {
            id: id.to_string(),
            author: member["uname"].as_str().filter(|name| !name.trim().is_empty()).unwrap_or("B 站用户").into(),
            avatar: member["avatar"].as_str().and_then(comment_image).unwrap_or_default(),
            created_at: row["ctime"].as_u64().filter(|time| *time <= 253_402_300_799).unwrap_or(0),
            by_uploader: uploader != 0 && author_id == Some(uploader),
            text: text.into(),
            body_markup: comment_markup(text, &row["content"]["emote"]),
            replies: row["rcount"].as_u64().unwrap_or(0),
            likes: row["like"].as_u64().unwrap_or(0),
        })
    }).collect();
    let more = raw.is_some_and(|rows| !rows.is_empty()) && u64::from(page).saturating_mul(size) < total;
    Ok(ffi::CommentPage { items, total, next: if more { page.saturating_add(1) } else { 0 } })
}

fn comment_image(value: &str) -> Option<String> {
    let url = if value.starts_with("//") { Url::parse(&format!("https:{value}")) }
        else if let Some(rest) = value.strip_prefix("http://") { Url::parse(&format!("https://{rest}")) }
        else { Url::parse(value) }.ok()?;
    if url.scheme() == "https" && url.port_or_known_default() == Some(443)
        && url.username().is_empty() && url.password().is_none()
        && url.host_str().is_some_and(|host| host.ends_with(".hdslb.com") || host.ends_with(".biliimg.com")) {
        Some(url.into())
    } else {
        None
    }
}

fn comment_markup(text: &str, emotes: &Value) -> String {
    if emotes.as_object().is_none_or(|items| items.is_empty()) { return String::new(); }
    let escape = |value: &str| html_escape::encode_text(value).replace('\n', "<br/>");
    let mut rendered = String::new();
    let mut rest = text;
    let mut images = 0;
    while images < 20 {
        let Some(open) = rest.find('[') else { break; };
        let Some(close) = rest[open..].find(']').map(|index| open + index + 1) else { break; };
        let token = &rest[open..close];
        if let Some(url) = emotes[token]["url"].as_str().and_then(comment_image) {
            rendered.push_str(&escape(&rest[..open]));
            rendered.push_str(&format!("<img src=\"{}\" width=\"19\" height=\"19\"/>", html_escape::encode_double_quoted_attribute(&url)));
            images += 1;
        } else {
            rendered.push_str(&escape(&rest[..close]));
        }
        rest = &rest[close..];
    }
    if images == 0 { return String::new(); }
    rendered.push_str(&escape(rest));
    rendered
}

async fn response_data(response: Response) -> Result<Value, Error> {
    let json: Value = response.error_for_status().map_err(network)?.json().await.map_err(network)?;
    match json["code"].as_i64() {
        Some(0) if !json["data"].is_null() => Ok(json["data"].clone()),
        Some(0) | None => Err(Error::NoData),
        Some(code) => Err(Error::Platform(code as i32, "请求未获站点接受".into())),
    }
}

pub fn network(error: reqwest::Error) -> Error {
    Error::Network(error.without_url().to_string())
}

pub(crate) fn session_header(cookie: &str) -> Option<HeaderValue> {
    let value = cookie.strip_prefix("SESSDATA=")?;
    if value.is_empty() || value.contains(';') { return None; }
    let mut header = HeaderValue::from_str(cookie).ok()?;
    header.set_sensitive(true);
    Some(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_ids_survive_qml_number_precision_and_pagination_ends() {
        let data = serde_json::json!({"page":{"count":21,"size":20},"replies":[{
            "rpid": 9007199254740993u64, "content":{"message":"评论"}, "rcount":2
        }]});
        let first = comment_page(&data, 1, 0).unwrap();
        assert_eq!(first.items[0].id, "9007199254740993");
        assert_eq!((first.items[0].replies, first.next), (2, 2));
        assert_eq!(comment_page(&data, 2, 0).unwrap().next, 0);
    }

    #[test]
    fn comment_metadata_and_mapped_emotes_cannot_inject_markup() {
        let data = serde_json::json!({"page":{"count":1}, "replies":[{
            "rpid":11,"ctime":1620000000,"member":{"mid":"42","uname":"作者","avatar":"//i0.hdslb.com/face.png"},
            "content":{"message":"<img src=\"https://foreign.test\">[doge]\n[bad]", "emote":{
                "[doge]":{"url":"https://i0.hdslb.com/doge.png"}, "[bad]":{"url":"https://foreign.test/bad.png"}
            }}
        }]});
        let page = comment_page(&data, 1, 42).unwrap();
        let row = &page.items[0];
        assert_eq!(row.avatar, "https://i0.hdslb.com/face.png");
        assert_eq!(row.created_at, 1620000000);
        assert!(row.by_uploader);
        assert!(row.body_markup.starts_with("&lt;img"));
        assert!(row.body_markup.contains("<img src=\"https://i0.hdslb.com/doge.png\""));
        assert!(row.body_markup.ends_with("<br/>[bad]"));
        assert!(comment_image("https://i0.hdslb.com.example.test/not-an-avatar").is_none());
    }

    #[test]
    fn cancelled_confirmation_cannot_replace_account() {
        let mut session = BiliSession::new().unwrap();
        session.confirmed = Some((4, HeaderValue::from_static("SESSDATA=fixture"), "测试账号".into(), String::new()));
        assert!(session.commit_login(3).is_err());
        session.cancel_login(4);
        assert!(session.commit_login(4).is_err());
        assert!(session.cookie.is_none());
    }

    #[test]
    fn restored_cookie_can_only_contain_the_bili_session() {
        assert!(session_header("SESSDATA=fixture%2C01").unwrap().is_sensitive());
        assert!(session_header("SESSDATA=").is_none());
        assert!(session_header("SESSDATA=a; unrelated=b").is_none());
        assert!(session_header("other=sample").is_none());
    }
}
