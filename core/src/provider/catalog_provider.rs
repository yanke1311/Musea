/// 只识别各平台的官方分享域名，不信任任意链接里的参数。
pub(crate) fn share_link(input: &str, provider: &str, hosts: &[&str]) -> Result<super::ResourceRef, crate::error::Error> {
    let trimmed = input.trim();
    let url = reqwest::Url::parse(trimmed).map_err(|_| crate::error::Error::InvalidInput)?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty()
        || url.password().is_some() || url.port().is_some()
        || !url.host_str().is_some_and(|host| hosts.contains(&host)) {
        return Err(crate::error::Error::InvalidInput);
    }
    // 分享链接仅识别平台归属，不开放导入或媒体流能力。
    Ok(super::ResourceRef { provider: provider.to_owned(), kind: super::ResourceKind::Track, id: trimmed.to_owned() })
}

/// 音乐目录插件复用同一个扫码客户端。每首歌按当前账号的实际可用性解析。
macro_rules! catalog_provider {
    ($name:ident, $id:expr, $display:expr, $description:expr, $hosts:expr) => {
        pub struct $name {
            info: super::ProviderInfo,
        }

        impl Default for $name {
            fn default() -> Self { Self::new() }
        }

        impl $name {
            pub fn new() -> Self {
                Self {
                    info: super::ProviderInfo {
                        id: $id,
                        name: $display,
                        description: $description,
                        capabilities: &[super::Capability::Account, super::Capability::Search,
                            super::Capability::Recommendation, super::Capability::Playback, super::Capability::Lyrics, super::Capability::Video, super::Capability::Ranking, super::Capability::Playlist],
                    },
                }
            }
        }

        impl super::MusicProvider for $name {
            fn info(&self) -> &super::ProviderInfo { &self.info }

            fn parse_link(&self, input: &str) -> Result<super::ResourceRef, crate::error::Error> {
                super::catalog_provider::share_link(input, $id, $hosts)
            }

            // 此同步入口没有登录凭证，目录查询只能经持有登录态的 Catalog 发起。
            fn search(&self, _: &super::SearchRequest, _: &super::Get<'_>) -> Result<super::SearchPage, crate::error::Error> { Err(crate::error::Error::LoginRequired($display.into())) }

            fn resolve(&self, _: &crate::session::Track, _: bool, _: &super::Get<'_>) -> Result<super::Resolved, crate::error::Error> { Err(crate::error::Error::LoginRequired($display.into())) }

        }
    };
}

pub(crate) use catalog_provider;
