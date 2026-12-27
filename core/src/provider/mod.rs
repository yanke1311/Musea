//! 音源插件系统：Rust 编译期内置插件 + 运行时注册与启用管理。
//!
//! 公共模块负责行为与流程，各平台插件负责差异。Engine 只通过 `ProviderRegistry`
//! 找到插件并调用通用能力；视频选集、字幕、评论这类只有 B 站需要的能力保留为
//! `BilibiliProvider` 的扩展方法，不进入通用接口。

mod model;
mod catalog_provider;
pub mod catalog;
pub mod bilibili;
pub mod qqmusic;
pub mod netease;

pub use model::{
    AccountState, AudioTrack, Availability, Capability, HttpMediaSource, LyricLine, MediaContext, PlaybackSource, ProviderAccount,
    ProviderInfo, ProviderStatus, Resolved, ResourceKind, ResourceRef, SearchItem, SearchPage, SearchRequest,
};
pub use bilibili::BilibiliProvider;
pub use qqmusic::QqMusicProvider;
pub use netease::NetEaseProvider;
pub use model::ids;

use crate::error::Error;
use crate::session::Track;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// 平台接口的 HTTP 传输。由调用方注入：Engine 用它附加超时与取消，测试用它脱离真实站点。
pub type Get<'a> = dyn Fn(&str, &[(&str, &str)]) -> Result<String, Error> + 'a;

/// 内置插件 ID 是否合法。资源键从数据库与跨端字符串恢复时用它校验来源。
pub fn is_builtin(id: &str) -> bool {
    matches!(id, ids::BILIBILI | ids::QQMUSIC | ids::NETEASE)
}

/// 音源插件的通用能力。未实现的能力返回 `Error::Unsupported`，不用空成功掩盖。
pub trait MusicProvider: Send + Sync {
    fn info(&self) -> &ProviderInfo;

    /// 识别本平台的链接或资源 ID。不是本平台的输入返回 `InvalidInput`。
    fn parse_link(&self, input: &str) -> Result<ResourceRef, Error>;

    fn search(&self, request: &SearchRequest, get: &Get<'_>) -> Result<SearchPage, Error>;

    /// 解析播放资源。`refresh` 为 true 表示这是自动恢复时的重新取源（短时效地址可能已过期）。
    /// 正常加载与异常恢复共用这一个入口，差异只通过参数表达。
    fn resolve(&self, track: &Track, refresh: bool, get: &Get<'_>) -> Result<Resolved, Error>;

    /// 用户可见的不可用原因（如尚未取得平台授权）；为空表示正常。
    fn notice(&self) -> String { String::new() }
}

/// 启用状态与账号状态按来源独立维护。播放 Worker、搜索 Worker、推荐 Worker 各自持有注册表，
/// 但共享这一份进程级状态：设置页改了开关、账号会话登录或退出，所有线程立即看到。
#[derive(Default)]
struct Shared {
    show_restricted: bool,
    rights: HashMap<String, catalog::Rights>,
    enabled: HashMap<String, bool>,
    accounts: HashMap<String, AccountState>,
    // 搜索和播放分属两个 Worker。只在取快照时持锁，网络请求不占锁。
    sessions: HashMap<String, Arc<netease_qq_music_api::models::LoginToken>>,
}

#[cfg(not(test))]
static SHARED: std::sync::LazyLock<Arc<RwLock<Shared>>> = std::sync::LazyLock::new(Default::default);

#[derive(Clone)]
pub struct ProviderRegistry {
    state: Arc<RwLock<Shared>>,
    providers: Arc<HashMap<String, Arc<dyn MusicProvider>>>,
    /// B 站专属扩展（选集、字幕等）需要具体类型；内置插件在注册时就明确持有。
    bilibili: Arc<BilibiliProvider>,
}

impl ProviderRegistry {
    /// 注册三个内置插件。默认全部启用；启用只表示允许配置，不等于参与在线内容。
    pub fn builtin() -> Self {
        let bilibili = Arc::new(BilibiliProvider::new());
        let qq = Arc::new(QqMusicProvider::new());
        let netease = Arc::new(NetEaseProvider::new());
        let providers: HashMap<String, Arc<dyn MusicProvider>> = HashMap::from([
            (bilibili.info().id.to_owned(), bilibili.clone() as Arc<dyn MusicProvider>),
            (qq.info().id.to_owned(), qq),
            (netease.info().id.to_owned(), netease),
        ]);
        #[cfg(not(test))]
        let state = SHARED.clone();
        #[cfg(test)]
        let state = Arc::default();
        Self { state, providers: Arc::new(providers), bilibili }
    }

    fn shared<T>(&self, read: impl FnOnce(&Shared) -> T) -> T {
        read(&self.state.read().unwrap_or_else(|p| p.into_inner()))
    }

    fn shared_mut(&self, write: impl FnOnce(&mut Shared)) {
        write(&mut self.state.write().unwrap_or_else(|p| p.into_inner()));
    }

    pub fn require(&self, id: &str, capability: Capability) -> Result<(), Error> {
        let provider = self.get(id)?;
        let info = provider.info();
        if !self.is_enabled(id) { return Err(Error::ProviderDisabled(info.name.into())); }
        if !info.has(capability) {
            let notice = provider.notice();
            return Err(Error::Unsupported(if notice.is_empty() { format!("{} 暂不支持此功能", info.name) } else { notice }));
        }
        match self.account(id) {
            AccountState::SignedIn => Ok(()),
            AccountState::Expired => Err(Error::LoginExpired(info.name.into())),
            AccountState::SigningIn => Err(Error::Unsupported(format!("正在恢复{}登录，请稍候", info.name))),
            AccountState::SignedOut => Err(Error::LoginRequired(info.name.into())),
        }
    }

    pub fn get(&self, id: &str) -> Result<Arc<dyn MusicProvider>, Error> {
        self.providers.get(id).cloned().ok_or_else(|| Error::Unsupported(format!("未安装的音源：{id}")))
    }

    pub fn bilibili(&self) -> &Arc<BilibiliProvider> { &self.bilibili }

    /// 固定顺序：QQ 音乐、网易云音乐、哔哩哔哩（头像分扇与侧栏共用）。
    pub fn ids(&self) -> Vec<&'static str> {
        [ids::QQMUSIC, ids::NETEASE, ids::BILIBILI].into_iter().filter(|id| self.providers.contains_key(*id)).collect()
    }

    /// 覆盖全部已启用插件的启用状态（从数据库恢复时调用）。
    pub fn set_enabled_map(&self, enabled: &HashMap<String, bool>) {
        self.shared_mut(|shared| shared.enabled = enabled.clone());
    }

    pub fn playable_only(&self) -> bool { self.shared(|s| !s.show_restricted) }

    pub fn set_playable_only(&self, value: bool) {
        self.shared_mut(|s| s.show_restricted = !value);
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.shared(|shared| shared.enabled.get(id).copied().unwrap_or(true))
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) {
        self.shared_mut(|shared| { shared.enabled.insert(id.to_owned(), enabled); });
    }

    pub fn account(&self, id: &str) -> AccountState {
        self.shared(|shared| shared.accounts.get(id).cloned().unwrap_or_default())
    }

    pub fn set_account(&self, id: &str, state: AccountState) {
        self.shared_mut(|shared| {
            if state != AccountState::SignedIn { shared.sessions.remove(id); shared.rights.remove(id); }
            shared.accounts.insert(id.to_owned(), state);
        });
    }

    /// 全部插件的状态，供设置页与界面动态生成入口。
    pub fn status(&self) -> Vec<ProviderStatus> {
        self.ids().into_iter().map(|id| self.status_of(id)).collect()
    }

    pub fn status_of(&self, id: &str) -> ProviderStatus {
        let provider = self.providers.get(id).expect("内置插件 id 必须已注册");
        ProviderStatus {
            info: provider.info().clone(),
            enabled: self.is_enabled(id),
            account: self.account(id),
            notice: provider.notice(),
        }
    }

    /// 当前可以参与在线内容（发现、搜索、排行榜）的插件。
    pub fn active(&self) -> Vec<Arc<dyn MusicProvider>> {
        self.ids().into_iter().filter(|id| self.status_of(id).active()).filter_map(|id| self.providers.get(id).cloned()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_require_active_accounts() {
        let registry = ProviderRegistry::builtin();
        for mask in 0..8 {
            for (index, id) in registry.ids().into_iter().enumerate() {
                let state = if mask & (1 << index) != 0 { AccountState::SignedIn } else { AccountState::SignedOut };
                registry.set_account(id, state);
            }
            let active = registry.active();
            assert_eq!(active.len(), (mask as u32).count_ones() as usize);
            for id in registry.ids() {
                let signed_in = registry.account(id) == AccountState::SignedIn;
                for capability in [Capability::Search, Capability::Recommendation, Capability::Playback] {
                    let expected = signed_in;
                    assert_eq!(registry.status_of(id).usable(capability), expected);
                    assert_eq!(registry.require(id, capability).is_ok(), expected);
                }
            }
        }
        registry.set_account(ids::NETEASE, AccountState::SignedOut);
        registry.set_account(ids::QQMUSIC, AccountState::SignedOut);
        registry.set_enabled(ids::BILIBILI, false);
        assert!(registry.active().is_empty());
        registry.set_enabled(ids::BILIBILI, true);
        registry.set_account(ids::BILIBILI, AccountState::Expired);
        assert!(registry.active().is_empty());
    }
}
