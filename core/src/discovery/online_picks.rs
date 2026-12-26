use super::with_cookie;
use crate::{search, source};
use reqwest::{
    Client,
    header::{HeaderValue, RANGE, REFERER},
};
use serde::Deserialize;
use std::{
    collections::HashSet,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::task::JoinSet;

const ORIGIN: &str = "https://music.163.com";
const PLAYLISTS: [u64; 3] = [3778678, 19723756, 2884035];
const SIMILAR_SEEDS: [u64; 4] = [347230, 187937, 1330348068, 186016];

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Song {
    #[serde(alias = "name")]
    title: String,
    #[serde(alias = "ar")]
    artists: Vec<Named>,
    #[serde(alias = "dt")]
    duration: u64,
}

#[derive(Deserialize)]
struct DeezerChart {
    data: Vec<DeezerTrack>,
}

#[derive(Deserialize)]
struct DeezerTrack {
    title: String,
    artist: Named,
    duration: u64,
}

impl From<DeezerTrack> for Song {
    fn from(track: DeezerTrack) -> Self {
        Self {
            title: track.title,
            artists: vec![track.artist],
            duration: track.duration.saturating_mul(1000),
        }
    }
}

async fn deezer_chart(client: &Client) -> Vec<Song> {
    let Ok(response) = client
        .get("https://api.deezer.com/chart/0/tracks")
        .query(&[("limit", 50)])
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    else {
        return Vec::new();
    };
    response
        .json::<DeezerChart>()
        .await
        .map(|chart| {
            chart
                .data
                .into_iter()
                .filter(|track| track.duration > 0)
                .map(Song::from)
                .collect()
        })
        .unwrap_or_default()
}

async fn qq_chart(client: &Client, rotation: usize) -> Vec<Song> {
    let body = serde_json::json!({
        "comm": { "ct": 24, "cv": 0 },
        "req": {
            "module": "musicToplist.ToplistInfoServer",
            "method": "GetDetail",
            "param": { "topid": 26, "offset": rotation % 4 * 15, "num": 15 }
        }
    });
    let Ok(response) = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header(REFERER, "https://y.qq.com/")
        .json(&body)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    else {
        return Vec::new();
    };
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    if body["req"]["code"].as_i64() != Some(0) {
        return Vec::new();
    }
    body["req"]["data"]["songInfoList"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let title = row["name"].as_str()?.to_owned();
            let artists = serde_json::from_value(row["singer"].clone()).ok()?;
            let duration = row["interval"].as_u64()?.checked_mul(1000)?;
            Some(Song {
                title,
                artists,
                duration,
            })
        })
        .collect()
}

async fn kugou_chart(client: &Client) -> Vec<Song> {
    let Ok(response) = client
        .get("https://m.kugou.com/rank/info/8888")
        .query(&[("json", "true")])
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    else {
        return Vec::new();
    };
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    body["songs"]["list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let (artist, title) = row["filename"].as_str()?.split_once(" - ")?;
            let duration = row["duration"].as_u64()?.checked_mul(1000)?;
            Some(Song {
                title: title.to_owned(),
                artists: vec![Named {
                    name: artist.to_owned(),
                }],
                duration,
            })
        })
        .collect()
}

async fn songs(client: &Client, path: &str, key: &str, id: u64) -> Vec<Song> {
    let Ok(response) = client
        .get(format!("{ORIGIN}{path}"))
        .query(&[(key, id)])
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    else {
        return Vec::new();
    };
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    if body["code"].as_i64() != Some(200) {
        return Vec::new();
    }
    body["playlist"]["tracks"]
        .as_array()
        .or_else(|| body["songs"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|row| serde_json::from_value(row.clone()).ok())
        .collect()
}

async fn themed_playlist(client: &Client, round: usize) -> Vec<Song> {
    let category = ["粤语", "华语", "日语", "爵士"][round % 4];
    let offset = ((round / 4 % 5) * 5).to_string();
    let Ok(response) = client
        .get(format!("{ORIGIN}/api/playlist/list"))
        .query(&[
            ("cat", category),
            ("limit", "5"),
            ("order", "hot"),
            ("offset", &offset),
        ])
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    else {
        return Vec::new();
    };
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let Some(playlists) = body["playlists"].as_array().filter(|rows| !rows.is_empty()) else {
        return Vec::new();
    };
    let Some(id) = playlists[(round / 4) % playlists.len()]["id"].as_u64() else {
        return Vec::new();
    };
    songs(client, "/api/v6/playlist/detail", "id", id).await
}

pub(super) async fn discover(
    client: &Client,
    cookie: Option<&HeaderValue>,
    round: usize,
) -> Vec<search::Item> {
    let Ok(public_client) = Client::builder()
        .user_agent("Mozilla/5.0")
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return Vec::new();
    };
    let day = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400) as usize;
    let rotation = day.wrapping_add(round);
    let (playlist, similar, themed, deezer, qq, kugou) = tokio::join!(
        songs(
            &public_client,
            "/api/v6/playlist/detail",
            "id",
            PLAYLISTS[rotation % 3]
        ),
        songs(
            &public_client,
            "/api/v1/discovery/simiSong",
            "songid",
            SIMILAR_SEEDS[rotation % 4]
        ),
        themed_playlist(&public_client, rotation),
        deezer_chart(&public_client),
        qq_chart(&public_client, rotation),
        kugou_chart(&public_client),
    );
    let mut keys = HashSet::new();
    let mut tasks = JoinSet::new();
    let rotate_candidates = |mut rows: Vec<Song>, count| {
        let len = rows.len().max(1);
        rows.rotate_left((day.wrapping_add(round.wrapping_mul(count))) % len);
        rows.into_iter().take(count)
    };
    let mut netease = rotate_candidates(themed, 1)
        .chain(rotate_candidates(playlist, 1))
        .chain(rotate_candidates(similar, 1));
    let mut deezer = rotate_candidates(deezer, 3);
    let mut qq = rotate_candidates(qq, 3);
    let mut kugou = rotate_candidates(kugou, 3);
    let candidates = (0..3).flat_map(move |_| {
        [netease.next(), deezer.next(), qq.next(), kugou.next()]
            .into_iter()
            .flatten()
    });
    let Ok(search_client) = search::client() else {
        return Vec::new();
    };
    let _ = search_client
        .get(source::REFERER)
        .timeout(Duration::from_secs(4))
        .send()
        .await;
    for (index, song) in candidates.enumerate() {
        let Some(artist) = song.artists.first() else {
            continue;
        };
        if song.title.trim().is_empty()
            || artist.name.trim().is_empty()
            || song.duration == 0
            || !keys.insert(normalized(&song.label()))
        {
            continue;
        }
        let search_client = search_client.clone();
        let client = client.clone();
        let cookie = cookie.cloned();
        tasks.spawn(async move {
            // Spread searches out so a refresh doesn't send them all at once.
            tokio::time::sleep(Duration::from_millis(index as u64 * 350)).await;
            match_song(&search_client, &client, cookie.as_ref(), &song)
                .await
                .map(|item| (index, item))
        });
    }
    let mut matches = Vec::new();
    while let Some(result) = tasks.join_next().await {
        if let Ok(Some(item)) = result {
            matches.push(item)
        }
    }
    matches.sort_by_key(|(index, _)| *index);
    matches.into_iter().map(|(_, row)| row).collect()
}

fn normalized(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Song {
    fn label(&self) -> String {
        format!(
            "{} · {}",
            self.artists
                .iter()
                .map(|artist| artist.name.as_str())
                .collect::<Vec<_>>()
                .join(" / "),
            self.title
        )
    }

    fn matches(&self, title: &str, seconds: u64) -> bool {
        let candidate = title.to_lowercase();
        let expected = self.title.to_lowercase();
        let name = expected
            .split(['(', '（'])
            .next()
            .unwrap_or_default()
            .trim();
        let markers = ["伴奏", "纯音乐", "重制", "remix"];
        let is_live = |text: &str| {
            ["live", "现场", "演唱会"]
                .iter()
                .any(|marker| text.contains(marker))
        };
        let is_cover = |text: &str| ["cover", "翻唱"].iter().any(|marker| text.contains(marker));
        let version_ok = markers
            .iter()
            .all(|marker| candidate.contains(marker) == expected.contains(marker));
        let title_matches = if name.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            candidate
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .any(|word| word == name)
        } else {
            candidate.contains(name)
        };
        !name.is_empty()
            && title_matches
            && version_ok
            && is_live(&candidate) == is_live(&expected)
            && is_cover(&candidate) == is_cover(&expected)
            && ![
                "鼓谱", "简谱", "教程", "试听", "片段", "合辑", "合集", "reaction", "8d",
            ]
            .iter()
            .any(|marker| candidate.contains(marker))
            && self
                .artists
                .iter()
                .all(|artist| normalized(title).contains(&normalized(&artist.name)))
            && self.duration.abs_diff(seconds.saturating_mul(1000)) <= 3000
    }
}

async fn match_song(
    search_client: &Client,
    client: &Client,
    cookie: Option<&HeaderValue>,
    song: &Song,
) -> Option<search::Item> {
    let mut initialized = true;
    let keyword = format!("{} {}", song.title, song.artists[0].name);
    let page = search::fetch(search_client, &mut initialized, &keyword, 1)
        .await
        .ok()?;
    let matching = page.items.into_iter().filter(|item| {
        let seconds = item.duration.split(':').try_fold(0_u64, |total, field| {
            Some(total.checked_mul(60)?.checked_add(field.parse().ok()?)?)
        });
        !item.cover.is_empty() && seconds.is_some_and(|seconds| song.matches(&item.title, seconds))
    });
    for mut item in matching.take(3) {
        let verified = tokio::time::timeout(
            Duration::from_secs(6),
            verify_video(client, cookie, Some(song), &item.bvid),
        )
        .await;
        if matches!(verified, Ok(Some(()))) {
            item.title = song.label();
            return Some(item);
        }
    }
    None
}

pub(super) async fn verify_bilibili(
    client: &Client,
    cookie: Option<&HeaderValue>,
    bvid: &str,
) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_secs(6),
            verify_video(client, cookie, None, bvid)
        )
        .await,
        Ok(Some(()))
    )
}

async fn verify_video(
    client: &Client,
    cookie: Option<&HeaderValue>,
    song: Option<&Song>,
    bvid: &str,
) -> Option<()> {
    let view = with_cookie(
        client
            .get(format!("{}/x/web-interface/view", source::API))
            .header(REFERER, source::REFERER)
            .query(&[("bvid", bvid)]),
        cookie,
    )
    .send()
    .await
    .ok()?
    .error_for_status()
    .ok()?
    .text()
    .await
    .ok()?;
    let (meta, parts) = source::parse_view(&view).ok()?;
    let part = parts.first()?;
    if song.is_some_and(|song| {
        parts.len() != 1 || !song.matches(&meta.title, u64::from(part.duration_secs))
    }) {
        return None;
    }
    let play = with_cookie(
        client
            .get(format!("{}/x/player/playurl", source::API))
            .header(REFERER, source::REFERER)
            .query(&[
                ("bvid", bvid),
                ("cid", &part.cid.to_string()),
                ("fnval", "16"),
            ]),
        cookie,
    )
    .send()
    .await
    .ok()?
    .error_for_status()
    .ok()?
    .text()
    .await
    .ok()?;
    for track in source::parse_audio(&play).ok()?.into_iter().take(2) {
        let Ok(mut response) = client
            .get(track.urls[0].clone())
            .header(REFERER, source::REFERER)
            .header(RANGE, "bytes=0-255")
            .send()
            .await
        else {
            continue;
        };
        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT
            && response
                .chunk()
                .await
                .ok()
                .flatten()
                .is_some_and(|chunk| !chunk.is_empty())
        {
            return Some(());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deezer_chart_duration_is_converted_for_version_matching() {
        let chart: DeezerChart = serde_json::from_str(
            r#"{"data":[{"title":"Example (Live)","duration":206,"artist":{"name":"The Band"}}]}"#,
        )
        .unwrap();
        let song = Song::from(chart.data.into_iter().next().unwrap());
        assert!(song.matches("The Band - Example (Live)", 206));
        assert!(!song.matches("The Band - Example", 206));
    }

    #[test]
    fn rejects_wrong_artist_version_and_length() {
        let song = Song {
            title: "一壶沸水 (Live)".into(),
            artists: vec![Named {
                name: "薛之谦".into(),
            }],
            duration: 205_622,
        };
        assert!(song.matches("薛之谦《一壶沸水》现场", 206));
        assert!(!song.matches("薛之谦《一壶沸水》录音室版", 206));
        assert!(!song.matches("薛之谦《一壶沸水》现场翻唱", 206));
        assert!(!song.matches("其他歌手《一壶沸水》现场", 206));
        assert!(!song.matches("薛之谦《一壶沸水》现场", 116));
    }

    #[test]
    fn numeric_title_must_be_a_whole_token() {
        let song = Song {
            title: "99".into(),
            artists: vec![Named {
                name: "TizzyT".into(),
            }],
            duration: 282_188,
        };
        assert!(song.matches("Tizzy T《99》", 283));
        assert!(!song.matches("Tizzy T《1999》", 283));
    }
}
