//! 音源插件的公共数据模型：插件描述、能力、账号状态、搜索与播放源描述。
//! 平台差异留在各 Provider 内部；这里只有跨平台稳定的契约。

use crate::session::TrackKey;
use reqwest::Url;

/// 内置插件 ID。发布后固定，数据库与跨端接口统一使用。
pub mod ids {
    pub const BILIBILI: &str = "bilibili";
    pub const QQMUSIC: &str = "qqmusic";
    pub const NETEASE: &str = "netease";
}

/// 插件声明的能力。未声明的能力界面不展示入口，调用返回 `Unsupported`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Capability {
    Search,
    Track,
    Playback,
    Playlist,
    Artist,
    Album,
    Lyrics,
    Recommendation,
    Ranking,
    Comments,
    Video,
    Episodes,
    Account,
    LinkImport,
}

impl Capability {
    /// 跨端使用的稳定编码。
    pub fn code(self) -> u8 {
        self as u8
    }
}

/// 插件基础信息。内置插件直接用 Rust 定义，不另维护 manifest。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    /// 一句话说明，用于设置页。
    pub description: &'static str,
    pub capabilities: &'static [Capability],
}

impl ProviderInfo {
    pub fn has(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }
}

/// 账号状态。登录凭证本身永远不出现在这里。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AccountState {
    #[default]
    SignedOut,
    /// 正在恢复登录态或等待扫码确认。
    SigningIn,
    SignedIn,
    /// 平台拒绝了对应用户的会话，需要重新登录。
    Expired,
}

/// 可以交给界面的账号资料。只含展示字段。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderAccount {
    pub provider: String,
    pub user_id: String,
    pub nickname: String,
    pub avatar: Option<String>,
}

/// 插件当前对用户可见的状态：启用、登录与可用能力三者相互独立。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderStatus {
    pub info: ProviderInfo,
    pub enabled: bool,
    pub account: AccountState,
    /// 用户可见的不可用原因；为空表示正常。
    pub notice: String,
}

impl ProviderStatus {
    /// 某项功能现在能否使用：已启用、已登录且平台支持。
    pub fn usable(&self, capability: Capability) -> bool {
        self.active() && self.info.has(capability)
    }

    /// 是否参与在线内容展示（发现、搜索、排行榜）。
    pub fn active(&self) -> bool {
        self.enabled && self.account == AccountState::SignedIn && self.notice.is_empty()
    }
}

/// 搜索结果的资源类型。B 站视频必须等用户选集后才能落成可播放条目，
/// 所以搜索结果不能强行提前解析成单曲。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Track,
    Album,
    Artist,
    Playlist,
    Video,
    Creator,
}

impl ResourceKind {
    pub fn code(self) -> u8 {
        self as u8
    }
}

/// 指向某个平台上一种资源的引用；`id` 由该平台解释。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRef {
    pub provider: String,
    pub kind: ResourceKind,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    pub keyword: String,
    /// 只保留这些资源类型；为空表示平台默认类型。
    pub kinds: Vec<ResourceKind>,
    pub page: u32,
}

/// 一条搜索结果。可播放资源带 `track`，其余只带资源引用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItem {
    pub provider: String,
    pub kind: ResourceKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: String,
    /// 平台给出的格式化时长，如 "2:42:02"；未知为空。
    pub duration: String,
    /// 直接可播放时存在（单曲）。
    pub track: Option<TrackKey>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchPage {
    pub items: Vec<SearchItem>,
    pub has_more: bool,
}

/// 同一媒体资源（一条音轨）的候选地址，按优先级排序。
/// 断流续传只能在同一分组内进行：不同音轨即使码率相同也可能是不同的字节流。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrack {
    pub id: Option<u64>,
    pub bandwidth: u64,
    pub codecs: Option<String>,
    pub urls: Vec<Url>,
}

/// 代理转发上游时需要的请求上下文。由 Provider 给出，普通输入不能决定任意请求头。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaContext {
    /// 上游要求的 Referer；不需要时为空。
    pub referer: Option<String>,
    /// 交给播放器的 Content-Type。
    pub content_type: String,
}

/// 可直接由媒体代理转发的 HTTP 媒体源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpMediaSource {
    pub tracks: Vec<AudioTrack>,
    pub context: MediaContext,
}

/// 播放源描述。首版只有 HTTP 直链有生产实现，其余先明确契约。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackSource {
    Http(HttpMediaSource),
    /// 平台要求使用官方 SDK 播放。
    PlatformSdk { reference: String },
    /// 只能在官方客户端打开。
    External { url: String },
}

/// 用户对某个具体资源的播放权益。权限不足绝不能交给自动重试。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    LoginRequired,
    SubscriptionRequired,
    PurchaseRequired,
    PreviewOnly,
    Unavailable,
}

/// 解析播放源的结果。`refined` 是解析后更精确的资源身份：
/// 历史上未指定分 P 的收藏在首次播放时才会落到具体分 P。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub refined: Option<TrackKey>,
    pub source: PlaybackSource,
}

/// 统一歌词模型。各平台原始数据在 Provider 内转换成它。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
    pub text: String,
    pub translation: Option<String>,
}
