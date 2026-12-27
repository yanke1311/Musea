use std::fmt;

/// 面向用户的错误。保持具体原因（用于日志/测试）与用户提示（用于界面）分离。
/// 多音源下必须区分「来源关闭 / 需要登录 / 无权限 / 不支持」与网络错误：
/// 前几类绝不能交给自动重试，否则会反复切换 CDN 而不是给出真实提示。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidInput,
    /// 平台接口返回的业务错误码。
    Platform(i32, String),
    NoData,
    NoAudio,
    NoVideo,
    NoPart,
    /// 音源插件已被用户关闭。
    ProviderDisabled(String),
    /// 需要登录对应平台。
    LoginRequired(String),
    /// 登录已过期，需要重新登录。
    LoginExpired(String),
    /// 当前资源没有播放权限（会员、付费等）。
    PermissionDenied,
    /// 当前资源仅支持试听。
    PreviewOnly,
    /// 当前客户端或平台授权不支持该操作。
    Unsupported(String),
    Network(String),
    Storage(String),
    Internal(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.user_message())
    }
}

impl std::error::Error for Error {}

impl Error {
    /// 直接展示给用户的中文提示，不包含签名地址或凭据。
    pub fn user_message(&self) -> String {
        match self {
            Error::InvalidInput => "无法识别的链接或 ID（目前支持 B 站视频链接与 BV 号）".into(),
            Error::Platform(code, msg) => format!("B 站返回 {code}：{msg}"),
            Error::NoData => "B 站未返回数据".into(),
            Error::NoAudio => "没有可播放的公开音轨（可能需要登录或该视频不支持）".into(),
            Error::NoVideo => "此分 P 暂无可播放的视频画面".into(),
            Error::NoPart => "这个视频没有所选分 P".into(),
            Error::ProviderDisabled(name) => format!("{name}音源已关闭，可在设置的「音源插件」中开启"),
            Error::LoginRequired(name) => format!("请先登录{name}"),
            Error::LoginExpired(name) => format!("{name}登录已过期，请重新登录"),
            Error::PermissionDenied => "当前歌曲需要相应权限才能播放".into(),
            Error::PreviewOnly => "当前歌曲仅支持试听".into(),
            Error::Unsupported(reason) => reason.clone(),
            Error::Network(reason) => {
                // 传输分类供内部重试使用，界面只展示具体原因。
                let detail = reason.strip_prefix('[').and_then(|s| s.split_once("] "))
                    .map_or(reason.as_str(), |(_, detail)| detail);
                format!("网络请求失败：{detail}")
            }
            Error::Storage(reason) => format!("本地数据读写失败：{reason}（原数据已保留）"),
            Error::Internal(reason) => format!("内部错误：{reason}"),
        }
    }

    /// 这类错误是否值得自动恢复（网络抖动、断流）。权限、登录、不支持一律不重试。
    pub fn recoverable(&self) -> bool {
        matches!(self, Error::Network(_) | Error::NoAudio | Error::NoData | Error::Internal(_))
    }
}

impl From<String> for Error {
    fn from(value: String) -> Self {
        Error::Internal(value)
    }
}

impl From<&str> for Error {
    fn from(value: &str) -> Self {
        Error::Internal(value.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_and_login_errors_are_never_retried() {
        for error in [
            Error::ProviderDisabled("QQ 音乐".into()),
            Error::LoginRequired("哔哩哔哩".into()),
            Error::LoginExpired("网易云音乐".into()),
            Error::PermissionDenied,
            Error::PreviewOnly,
            Error::Unsupported("等待授权".into()),
            Error::Platform(-403, "访问权限不足".into()),
        ] {
            assert!(!error.recoverable(), "{error:?} 不应自动重试");
        }
        assert!(Error::Network("timeout".into()).recoverable());
    }
}
