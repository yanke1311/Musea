use super::catalog_provider::catalog_provider;

catalog_provider!(
    QqMusicProvider,
    super::ids::QQMUSIC,
    "QQ 音乐",
    "个性推荐、排行榜、歌单",
    &["y.qq.com", "i.y.qq.com", "c6.y.qq.com"]
);

#[cfg(test)]
mod tests {
    use super::super::{Capability, MusicProvider, ResourceKind, SearchRequest};
    use super::*;
    use crate::error::Error;

    #[test]
    fn recognizes_only_official_qq_music_links() {
        let provider = QqMusicProvider::new();
        let link = provider.parse_link("https://y.qq.com/n/ryqq/songDetail/003abc").unwrap();
        assert_eq!((link.provider.as_str(), link.kind), (super::super::ids::QQMUSIC, ResourceKind::Track));
        assert!(provider.parse_link("https://y.qq.com.example.com/song").is_err(), "只接受确切的官方域名");
        assert!(provider.parse_link("https://music.163.com/song?id=186016").is_err());
        assert!(provider.parse_link("BV1na4y1V7so").is_err());
    }

    #[test]
    fn catalog_queries_cannot_use_an_anonymous_transport() {
        let provider = QqMusicProvider::new();
        assert!(provider.info().has(Capability::Account));
        assert!(provider.info().has(Capability::Search));
        let search = provider.search(&SearchRequest { keyword: "晴天".into(), kinds: vec![], page: 1 }, &|_, _| Ok(String::new()));
        assert!(matches!(search, Err(Error::LoginRequired(_))));
        assert!(provider.info().has(Capability::Playback));
    }
}
