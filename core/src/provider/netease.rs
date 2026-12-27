use super::catalog_provider::catalog_provider;

catalog_provider!(
    NetEaseProvider,
    super::ids::NETEASE,
    "网易云音乐",
    "每日推荐、个性歌单、排行榜",
    &["music.163.com", "y.music.163.com"]
);

#[cfg(test)]
mod tests {
    use super::super::{MusicProvider, ResourceKind};
    use super::*;
    use crate::error::Error;
    use crate::session::{Track, TrackKey};

    #[test]
    fn recognizes_only_official_netease_links() {
        let provider = NetEaseProvider::new();
        let link = provider.parse_link("https://music.163.com/song?id=186016").unwrap();
        assert_eq!((link.provider.as_str(), link.kind), (super::super::ids::NETEASE, ResourceKind::Track));
        assert!(provider.parse_link("https://music.163.com.example.com/song").is_err());
        assert!(provider.parse_link("https://y.qq.com/n/ryqq/songDetail/003abc").is_err());
    }

    #[test]
    fn anonymous_transport_cannot_play() {
        let provider = NetEaseProvider::new();
        let track = Track {
            key: TrackKey { provider: super::super::ids::NETEASE.into(), source_id: "186016".into() },
            title: "晴天".into(), artist: "周杰伦".into(), cover: String::new(), album: None, duration_ms: None,
        };
        let resolved = provider.resolve(&track, false, &|_, _| panic!("未授权不得发起平台请求"));
        assert!(matches!(resolved, Err(Error::LoginRequired(_))));
    }
}
