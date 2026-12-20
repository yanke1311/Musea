//! Shared release protocol. Only the UI thread's worker calls these blocking entry points.
use crate::UpdateInfo;
use reqwest::{Client, StatusCode, Url, header, redirect};
use ring::digest::{Context, SHA256};
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const RELEASES: &str = "https://github.com/yanke1311/Musea/releases";
const API: &str = "https://api.github.com/repos/yanke1311/Musea/releases/latest";
const INVALID: &str = "无法识别 GitHub 返回的正式版本。";
const NETWORK: &str = "无法连接 GitHub 检查更新，请稍后重试。";
const DISK: &str = "无法写入更新文件，请检查磁盘空间和目录权限。";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: Option<u64>,
    digest: Option<String>,
}

fn version(value: &str) -> Option<[u32; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(numbers)
}

fn parse(bytes: &[u8], current: &str, platform: &str) -> Result<UpdateInfo, String> {
    let release: Release = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let tag = release.tag_name.strip_prefix('v').ok_or(INVALID)?;
    if release.draft || release.prerelease {
        return Err(INVALID.into());
    }
    if version(tag).ok_or(INVALID)? <= version(current).ok_or(INVALID)? {
        return Ok(UpdateInfo::default());
    }
    let mut info = UpdateInfo {
        version: tag.into(),
        notes: release
            .body
            .unwrap_or_default()
            .trim()
            .chars()
            .take(1500)
            .collect(),
        ..Default::default()
    };
    let name = format!("Musea-{tag}-{platform}");
    if let Some(asset) = release
        .assets
        .into_iter()
        .find(|a| a.name == name && a.state == "uploaded")
    {
        info.name = name;
        info.size = asset.size.unwrap_or_default();
        info.digest = asset
            .digest
            .as_deref()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !(1..=1_073_741_824).contains(&info.size) || info.digest.is_empty() {
            info.size = 0;
        }
    }
    Ok(info)
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("Musea-updater")
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(30))
        .redirect(redirect::Policy::custom(|attempt| {
            let u = attempt.url();
            if attempt.previous().len() < 5
                && u.scheme() == "https"
                && u.port().is_none()
                && u.username().is_empty()
                && u.password().is_none()
                && matches!(
                    u.host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| NETWORK.to_owned())
}

// The desktop integration test serves API and package fixtures on the same loopback port.
fn fixture(endpoint: &str) -> Result<Url, String> {
    Url::parse(endpoint)
        .ok()
        .filter(|url| url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
        .ok_or_else(|| INVALID.into())
}

async fn query(
    client: &Client,
    url: &str,
    current: &str,
    platform: &str,
) -> Result<UpdateInfo, String> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "检查更新超时，请检查网络或代理。"
            } else {
                NETWORK
            }
        })?;
    match response.status().as_u16() {
        200 => (),
        404 => return Err("暂时没有可查询的公开正式版本。".into()),
        429 | 403
            if response
                .headers()
                .get("x-ratelimit-remaining")
                .is_some_and(|v| v == "0")
                || response.status() == 429 =>
        {
            return Err("GitHub 请求额度已用完，请稍后重试或打开下载页。".into());
        }
        403 => return Err("GitHub 拒绝访问，请检查网络或代理。".into()),
        _ => return Err(NETWORK.into()),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > 1024 * 1024 {
            return Err(INVALID.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    parse(&bytes, current, platform)
}

pub fn check_update(current: &str, platform: &str, endpoint: &str) -> Result<UpdateInfo, String> {
    runtime()?.block_on(async {
        let client = client()?;
        let (manifest, api) = if endpoint.is_empty() {
            (
                format!("{RELEASES}/latest/download/latest.json"),
                API.to_owned(),
            )
        } else {
            let url = fixture(endpoint)?;
            (
                format!("{}/latest.json", url.origin().ascii_serialization()),
                url.to_string(),
            )
        };
        if let Ok(info) = query(&client, &manifest, current, platform).await {
            if info.version.is_empty() || info.size > 0 {
                return Ok(info);
            }
        }
        match query(&client, &api, current, platform).await {
            Err(error) if endpoint.is_empty() => {
                // Older releases have no index. A canonical GitHub redirect proves
                // the version only, never the integrity of an installer.
                let page = client
                    .head(format!("{RELEASES}/latest"))
                    .timeout(Duration::from_secs(10))
                    .send()
                    .await;
                page.ok()
                    .filter(|r| r.status().is_success())
                    .and_then(|r| page_version(r.url().as_str(), current))
                    .ok_or(error)
            }
            result => result,
        }
    })
}

fn page_version(url: &str, current: &str) -> Option<UpdateInfo> {
    let tag = url.strip_prefix(&format!("{RELEASES}/tag/v"))?;
    let mut info = UpdateInfo::default();
    if version(tag)? > version(current)? {
        info.version = tag.to_owned();
    }
    Some(info)
}

#[cfg(test)]
#[test]
fn page_fallback_never_authorizes_download() {
    let url = format!("{RELEASES}/tag/v1.10.0");
    let info = page_version(&url, "1.9.0").unwrap();
    assert_eq!(info.version, "1.10.0");
    assert_eq!(info.size, 0);
    assert!(page_version(&url, "1.10.0").unwrap().version.is_empty());
    assert!(page_version(&format!("{url}-rc1"), "1.9.0").is_none());
    assert!(page_version("https://example.org/tag/v1.10.0", "1.9.0").is_none());
}

fn verify(path: &Path, expected: &str) -> Result<(), String> {
    let mut file = File::open(path).map_err(|_| DISK)?;
    let mut hash = Context::new(&SHA256);
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|_| DISK)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let hex: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if hex != expected {
        drop(file);
        fs::remove_file(path).map_err(|_| DISK)?;
        return Err("安装包校验失败，请重新下载。".into());
    }
    Ok(())
}

pub fn download_update(info: &UpdateInfo, path: &str, endpoint: &str) -> Result<(), String> {
    if info.size == 0
        || info.digest.len() != 64
        || version(&info.version).is_none()
        || info.name.contains(['/', '\\', '?', '#'])
    {
        return Err(INVALID.into());
    }
    let base = if endpoint.is_empty() {
        RELEASES.to_owned()
    } else {
        format!(
            "{}/yanke1311/Musea/releases",
            fixture(endpoint)?.origin().ascii_serialization()
        )
    };
    let url = format!("{base}/download/v{}/{}", info.version, info.name);
    let path = Path::new(path);
    runtime()?.block_on(async {
        let client = client()?;
        // Bounded ranges also work through proxies that stall on large, open-ended transfers.
        const BLOCK: u64 = 4 * 1024 * 1024;
        let mut failures = 0;
        while failures < 3 {
            if failures > 0 {
                tokio::time::sleep(Duration::from_secs(failures)).await;
            }
            let offset = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            if offset == info.size {
                return verify(path, &info.digest);
            }
            let offset = if offset > info.size { 0 } else { offset };
            let end = (offset + BLOCK).min(info.size);
            let mut req = client.get(&url).header(header::ACCEPT_ENCODING, "identity");
            if offset > 0 || end < info.size {
                req = req.header(header::RANGE, format!("bytes={offset}-{}", end - 1));
            }
            failures += 1;
            let Ok(mut res) = req.send().await else {
                continue;
            };
            let (mut received, limit) = match res.status() {
                StatusCode::OK => (0, info.size),
                StatusCode::PARTIAL_CONTENT => {
                    let expected = format!("bytes {offset}-{}/{}", end - 1, info.size);
                    if res
                        .headers()
                        .get(header::CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                        != Some(expected.as_str())
                    {
                        return Err("服务器返回的续传位置不正确。".into());
                    }
                    (offset, end)
                }
                StatusCode::RANGE_NOT_SATISFIABLE if offset > 0 => {
                    fs::remove_file(path).map_err(|_| DISK)?;
                    continue;
                }
                status if status.is_server_error() => continue,
                status => {
                    return Err(format!(
                        "下载请求失败（HTTP {}），可打开下载页。",
                        status.as_u16()
                    ));
                }
            };
            let mut file = File::options()
                .write(true)
                .create(true)
                .append(received > 0)
                .truncate(received == 0)
                .open(path)
                .map_err(|_| DISK)?;
            while let Ok(Some(chunk)) = res.chunk().await {
                received += chunk.len() as u64;
                if received > limit {
                    return Err("安装包大小与更新清单不符。".into());
                }
                file.write_all(&chunk).map_err(|_| DISK)?;
            }
            drop(file);
            if received == info.size {
                return verify(path, &info.digest);
            }
            if received == limit {
                failures = 0;
            }
        }
        Err("下载中断，已保留进度，可重试或打开下载页。".into())
    })
}
