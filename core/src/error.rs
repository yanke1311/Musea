use std::fmt;

/// 面向用户的错误。保持具体原因（用于日志/测试）与用户提示（用于界面）分离。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidInput,
    Platform(i32, String),
    NoData,
    NoAudio,
    NoVideo,
    NoPart,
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
            Error::InvalidInput => "请输入 BV 号或完整的 B 站视频链接".into(),
            Error::Platform(code, msg) => format!("B 站返回 {code}：{msg}"),
            Error::NoData => "B 站未返回数据".into(),
            Error::NoAudio => "没有可播放的公开音轨（可能需要登录或该视频不支持）".into(),
            Error::NoVideo => "此分 P 暂无可播放的视频画面".into(),
            Error::NoPart => "这个视频没有所选分 P".into(),
            Error::Network(reason) => format!("网络请求失败：{reason}"),
            Error::Storage(reason) => format!("本地数据读写失败：{reason}（原数据已保留）"),
            Error::Internal(reason) => format!("内部错误：{reason}"),
        }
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
