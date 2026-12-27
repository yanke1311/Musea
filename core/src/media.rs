//! 媒体转发：仅监听 loopback 的动态端口，不透明令牌指向已校验的 HTTPS 音源。
//! 令牌按播放会话登记与撤销；旧会话令牌撤销后自然失效。
//!
//! 音频源登记为同一音轨的候选地址列表（同一媒体资源在不同 CDN 节点上的副本）：
//!   - 首次连接失败时在列表内换节点，下游只看到最终成功的响应，不会收到中间的 502；
//!   - 传输中断时按 Range 从断点续传，下游连接与响应头保持不变；
//!   - 只有范围、总长度与资源标识校验通过才拼接数据，否则终止数据流，交由播放器按时间点恢复。
//!
//! 视频预览保持单地址直接转发。

use crate::provider::MediaContext;
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Path, State},
    http::{self, HeaderMap, HeaderValue, Method, StatusCode},
    response::Response,
    routing::get,
};
use futures_core::Stream;
use reqwest::{Client, Url};
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::sync::watch;
use uuid::Uuid;

type ByteStream = Pin<Box<dyn Stream<Item = reqwest::Result<Bytes>> + Send>>;
type ResumeFuture = Pin<Box<dyn std::future::Future<Output = Result<(usize, ByteStream), Option<Failure>>> + Send>>;

/// 一次上游访问的失败归类：决定换节点、续传还是放弃，也是诊断日志里的 `reason`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// 尚未拿到响应：DNS、连接、TLS、等待响应头超时。
    Connect,
    /// 上游返回非成功状态码。
    Status(u16),
    /// 已拿到响应，读取数据时连接出错或被重置。
    Read,
    /// 已知应读取的长度，但数据提前结束。
    Truncated,
    /// 续传响应的范围、总长度或 Content-Length 与请求不符，节点没有正确支持 Range。
    Validator,
    /// 跨节点续传缺少一致的强 ETag，无法证明是同一份字节。这不是节点故障，
    /// 只是放弃在代理层拼接，改由播放器按时间点恢复。
    Unverifiable,
}

impl Failure {
    fn label(self) -> &'static str {
        match self {
            Failure::Connect => "connect",
            Failure::Status(_) => "status",
            Failure::Read => "read",
            Failure::Truncated => "truncated",
            Failure::Validator => "validator",
            Failure::Unverifiable => "unverifiable",
        }
    }

    /// 诊断日志片段，只含 CDN 主机与失败类别，不含完整地址。
    fn describe(self, host: &str) -> String {
        match self {
            Failure::Status(code) => format!("host={host} reason=status status={code}"),
            failure => format!("host={host} reason={}", failure.label()),
        }
    }
}

/// 数据已向下游交付后异常终止的记录；Engine 据此区分自然播完与断流。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interrupt {
    pub url: Url,
    /// 终止时已交付字节数对应的资源内绝对偏移。
    pub offset: u64,
    /// 最初触发续传的失败原因。
    pub failure: Failure,
    /// 断掉的那条请求的序号：只有更晚发起的请求才能证明播放已经恢复。
    seq: u64,
}

/// 令牌下的上游故障汇总，供 Engine 在恢复时避开失败节点、判断断流。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub failures: Vec<(Url, Failure)>,
    pub interrupted: Option<Interrupt>,
    /// 代理层为这个令牌花在换节点与续传上的时间；Engine 把它计入恢复预算，避免多层重试叠加。
    pub recovery_spent: Duration,
}

/// 恢复预算：限制单个请求的换节点与续传次数及等待时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// 首次连接最多尝试的地址数（含第一个）。
    pub open_attempts: usize,
    /// 首次连接所有地址共用的等待预算。
    pub open_budget: Duration,
    /// 单个地址等待响应头的上限；不约束拿到响应后的数据读取。
    pub attempt_timeout: Duration,
    /// 单个请求最多续传次数。
    pub resumes: u8,
    /// 续传所有节点共用的等待预算。
    pub resume_budget: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            open_attempts: 3,
            open_budget: Duration::from_secs(10),
            attempt_timeout: Duration::from_secs(5),
            resumes: 2,
            resume_budget: Duration::from_secs(10),
        }
    }
}

#[derive(Default)]
struct Record {
    failures: Vec<(Url, Failure)>,
    interrupted: Option<Interrupt>,
    recovery_spent: Duration,
    accounted_until: Option<tokio::time::Instant>,
    completed_seq: Option<u64>,
}

/// 一个令牌背后的媒体源与运行期状态，由代理请求和 Engine 共享。
struct SourceState {
    urls: Arc<[Url]>,
    video: bool,
    /// 上游请求要求的 Referer 与交给播放器的媒体类型，由 Provider 按来源给出。
    context: MediaContext,
    /// 撤销信号：新请求被拒，在途请求停止换节点与续传。
    revoked: watch::Sender<bool>,
    /// 最近一次真正交出媒体数据的候选下标。
    preferred: AtomicUsize,
    /// 请求序号，按发起顺序递增。
    next_seq: AtomicU64,
    /// 本轮恢复的整体截止时间；只在恢复加载期间有效，播放器就绪后由 Engine 解除。
    deadline: Mutex<Option<tokio::time::Instant>>,
    record: Mutex<Record>,
}

impl SourceState {
    fn host(&self, index: usize) -> &str {
        self.urls.get(index).and_then(|url| url.host_str()).unwrap_or("?")
    }

    /// 记录一次上游故障；同一地址的同一类故障只记一次。
    fn record(&self, index: usize, failure: Failure) {
        let Some(url) = self.urls.get(index) else { return };
        let mut record = self.record.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !record.failures.iter().any(|(seen, seen_failure)| seen == url && *seen_failure == failure) {
            record.failures.push((url.clone(), failure));
        }
    }

    fn add_effort(&self, start: tokio::time::Instant) {
        let mut record = self.record.lock().unwrap_or_else(|p| p.into_inner());
        let now = tokio::time::Instant::now();
        // 并行 Range 请求等待同一个节点的时间只扣一次。
        let since = record.accounted_until.map_or(start, |last| last.max(start));
        record.recovery_spent += now.saturating_duration_since(since);
        record.accounted_until = Some(now);
    }

    fn aborted(&self, interrupt: Interrupt) {
        let mut record = self.record.lock().unwrap_or_else(|p| p.into_inner());
        if record.completed_seq.is_some_and(|seq| seq >= interrupt.seq)
            || record.interrupted.as_ref().is_some_and(|old| old.seq >= interrupt.seq)
        {
            return;
        }
        record.interrupted = Some(interrupt);
    }

    /// 候选地址真正交出了媒体数据：之后的请求从这里开始，不再先撞已知有问题的节点。
    fn note_read(&self, index: usize) {
        self.preferred.store(index, Ordering::Relaxed);
    }

    /// 本轮恢复的截止时间与自身预算取较早者；没有截止时间时就是自身预算。
    fn budget(&self, budget: Duration) -> Duration {
        let now = tokio::time::Instant::now();
        match *self.deadline.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) {
            Some(deadline) if deadline < now + budget => deadline.saturating_duration_since(now),
            _ => budget,
        }
    }

    /// 比断流更晚发起、且完整送达的请求说明播放已经恢复，清除异常终止记录。
    /// 更早发出、只是晚完成的请求不算：它成功不代表断掉的那条数据流已恢复。
    fn recovered(&self, seq: u64) {
        let mut record = self.record.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        record.completed_seq = Some(record.completed_seq.map_or(seq, |old| old.max(seq)));
        if record.interrupted.as_ref().is_some_and(|interrupt| interrupt.seq < seq) {
            record.interrupted = None;
        }
    }
}

#[derive(Clone)]
pub struct MediaRouter {
    client: Client,
    sources: Arc<RwLock<HashMap<Uuid, Arc<SourceState>>>>,
    policy: Policy,
}

impl MediaRouter {
    pub fn new(client: Client) -> Self {
        Self { client, sources: Arc::new(RwLock::new(HashMap::new())), policy: Policy::default() }
    }

    /// 调整恢复预算（测试缩短等待用）；须在 `into_router` 之前调用。
    #[cfg(test)]
    pub fn set_policy(&mut self, policy: Policy) { self.policy = policy; }

    /// 登记同一音轨的候选地址（已按优先级排序），返回不透明的本地播放地址令牌。
    /// 登记同一音轨的候选地址（已按优先级排序），返回不透明的本地播放地址令牌。
    /// `context` 由 Provider 给出：代理按它附加 Referer、声明媒体类型；普通输入不能决定请求头。
    pub fn register_until(&self, urls: Vec<Url>, deadline: Option<std::time::Instant>, context: MediaContext) -> Result<Uuid, String> {
        if urls.is_empty() { return Err("没有可用的音源地址".to_owned()); }
        self.insert(urls, false, deadline, context)
    }

    /// 视频预览只有一个地址，不做换节点与续传（B 站专属）。
    pub fn register_video(&self, upstream: Url, context: MediaContext) -> Result<Uuid, String> {
        self.insert(vec![upstream], true, None, context)
    }

    #[cfg(test)]
    pub fn register(&self, urls: Vec<Url>) -> Result<Uuid, String> {
        self.register_until(urls, None, test_context("audio/mp4"))
    }

    fn insert(&self, urls: Vec<Url>, video: bool, deadline: Option<std::time::Instant>, context: MediaContext) -> Result<Uuid, String> {
        let token = Uuid::new_v4();
        let (revoked, _) = watch::channel(false);
        let state = Arc::new(SourceState {
            urls: urls.into(),
            video,
            context,
            revoked,
            preferred: AtomicUsize::new(0),
            next_seq: AtomicU64::new(0),
            deadline: Mutex::new(deadline.map(tokio::time::Instant::from_std)),
            record: Mutex::new(Record::default()),
        });
        self.sources
            .write()
            .map_err(|_| "媒体路由状态异常".to_owned())?
            .insert(token, state);
        Ok(token)
    }

    /// 播放器已就绪：解除本轮恢复的截止时间，之后的请求只受默认预算约束。
    pub fn release_deadline(&self, token: Option<Uuid>) {
        let Some(state) = token.and_then(|token| self.source(&token)) else { return };
        *state.deadline.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// 撤销指定令牌；用于切歌时让旧会话地址立即失效，并取消在途的重连。
    pub fn revoke(&self, token: Option<Uuid>) {
        let Some(token) = token else { return };
        let Ok(mut map) = self.sources.write() else { return };
        if let Some(state) = map.remove(&token) {
            // Sender::send 在没有接收者时会放弃写入，而正常播放期间恰恰没有接收者；必须无条件写入。
            let _ = state.revoked.send_replace(true);
        }
    }

    pub fn url(&self, port: u16, token: Uuid) -> String {
        format!("http://127.0.0.1:{port}/audio/{token}")
    }

    pub fn video_url(&self, port: u16, token: Uuid) -> String {
        format!("http://127.0.0.1:{port}/video/{token}.mp4")
    }

    /// 令牌当前的首选地址与类型。
    #[cfg(test)]
    pub fn lookup(&self, token: &Uuid) -> Option<(Url, bool)> {
        let state = self.source(token)?;
        Some((state.urls.first()?.clone(), state.video))
    }

    /// 加载耗时已由 Engine 结算，或连续播放已达到健康阈值。
    pub fn reset_effort(&self, token: Option<Uuid>) {
        if let Some(state) = token.and_then(|id| self.source(&id)) {
            let mut record = state.record.lock().unwrap_or_else(|p| p.into_inner());
            record.recovery_spent = Duration::ZERO;
            record.accounted_until = Some(tokio::time::Instant::now());
        }
    }

    /// 本令牌下的上游故障、最近一次异常终止与代理层恢复耗时；令牌撤销后不再可查。
    pub fn outcome(&self, token: &Uuid) -> Option<Outcome> {
        let state = self.source(token)?;
        let record = state.record.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        Some(Outcome {
            failures: record.failures.clone(),
            interrupted: record.interrupted.clone(),
            recovery_spent: record.recovery_spent,
        })
    }

    /// 路由表锁只在这里短暂持有，网络请求期间不持有任何锁。
    fn source(&self, token: &Uuid) -> Option<Arc<SourceState>> {
        self.sources.read().ok()?.get(token).cloned()
    }

    pub fn into_router(self) -> Router {
        Router::new()
            .route("/{kind}/{token}", get(proxy_media))
            .with_state(self)
    }
}

/// 测试用请求上下文：B 站形态的 Referer，媒体类型按场景指定。
#[cfg(test)]
fn test_context(content_type: &str) -> MediaContext {
    MediaContext { referer: Some("https://www.bilibili.com/".into()), content_type: content_type.to_owned() }
}

/// 只转发这些响应头；其余（尤其上游 Set-Cookie）一律丢弃。
pub const FORWARDED_HEADERS: [http::HeaderName; 3] = [
    http::header::CONTENT_LENGTH,
    http::header::CONTENT_RANGE,
    http::header::ACCEPT_RANGES,
];

/// 仅接受上游成功或 416；其余映射为网关错误。纯函数便于测试范围语义。
pub fn is_acceptable_upstream(status: StatusCode) -> bool {
    status.is_success() || status == StatusCode::RANGE_NOT_SATISFIABLE
}

/// 音频与视频共用的下游响应头：统一内容类型；上游对 206 没有声明 Range 支持时补上
/// `Accept-Ranges`，其余只转发白名单内的头。
fn media_head(response: &reqwest::Response, content_type: &str) -> http::response::Builder {
    let mut head = Response::builder().status(response.status());
    if response.status().is_success() {
        head = head.header(http::header::CONTENT_TYPE, content_type);
        if response.status() == StatusCode::PARTIAL_CONTENT
            && !response.headers().contains_key(http::header::ACCEPT_RANGES)
        {
            head = head.header(http::header::ACCEPT_RANGES, "bytes");
        }
    }
    for name in FORWARDED_HEADERS {
        if let Some(value) = response.headers().get(&name) { head = head.header(name, value); }
    }
    head
}

/// 单个下游请求对应的上游访问上下文。
#[derive(Clone)]
struct Upstream {
    client: Client,
    source: Arc<SourceState>,
}

impl Upstream {
    fn request(&self, method: Method, index: usize, range: Option<HeaderValue>) -> reqwest::RequestBuilder {
        let mut request = self.client.request(method, self.source.urls[index].clone());
        if let Some(referer) = &self.source.context.referer {
            request = request.header(http::header::REFERER, referer.clone());
        }
        if let Some(range) = range {
            request = request.header(http::header::RANGE, range);
        }
        request
    }
}

enum OpenError {
    /// 候选地址耗尽或预算用完。
    Exhausted(Failure),
    /// 上游限流：不再尝试其他地址，立即结束。
    RateLimited,
    /// 令牌已撤销。
    Revoked,
}

impl From<OpenError> for StatusCode {
    fn from(error: OpenError) -> Self {
        match error {
            OpenError::Exhausted(_) | OpenError::RateLimited => StatusCode::BAD_GATEWAY,
            OpenError::Revoked => StatusCode::NOT_FOUND,
        }
    }
}

/// 按候选顺序连接上游，直到拿到成功或 416 响应。从最近交出过数据的节点开始；
/// 失败分类写入共享状态，下游只会看到最终结果，不会收到中间某次尝试的 502。
async fn open(
    upstream: &Upstream,
    method: Method,
    range: Option<HeaderValue>,
    attempts: usize,
    budget: Duration,
    attempt_timeout: Duration,
) -> Result<(reqwest::Response, usize), OpenError> {
    let count = upstream.source.urls.len();
    if count == 0 { return Err(OpenError::Exhausted(Failure::Connect)); }
    let started = tokio::time::Instant::now();
    let deadline = started + upstream.source.budget(budget);
    let first = upstream.source.preferred.load(Ordering::Relaxed) % count;
    let mut revoked = upstream.source.revoked.subscribe();
    let mut last = Failure::Connect;
    let mut failures = 0usize;
    let result = 'attempts: {
        for (attempt, index) in (first..first + attempts.min(count)).map(|index| index % count).enumerate() {
            if *revoked.borrow() { break 'attempts Err(OpenError::Revoked); }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() { break; }
            let request = upstream.request(method.clone(), index, range.clone());
            // 令牌撤销时立即放弃等待；正常情况下每个地址最多等 attempt_timeout 的响应头。
            let sent = tokio::select! {
                result = tokio::time::timeout(remaining.min(attempt_timeout), request.send()) => result,
                _ = revoked.changed() => break 'attempts Err(OpenError::Revoked),
            };
            let host = upstream.source.host(index);
            let elapsed_ms = started.elapsed().as_millis();
            match sent {
                Err(_) | Ok(Err(_)) => {
                    failures += 1;
                    upstream.source.record(index, Failure::Connect);
                    eprintln!("[media] audio open failed {} attempt={} elapsed_ms={elapsed_ms}", Failure::Connect.describe(host), attempt + 1);
                    last = Failure::Connect;
                }
                Ok(Ok(response)) => match response.status() {
                    StatusCode::RANGE_NOT_SATISFIABLE => break 'attempts Ok((response, index)),
                    StatusCode::TOO_MANY_REQUESTS => {
                        failures += 1;
                        // 遵守服务端限流：换地址只会继续触发限制，直接交给播放器层延后处理。
                        upstream.source.record(index, Failure::Status(429));
                        eprintln!("[media] audio open failed {} attempt={} elapsed_ms={elapsed_ms}", Failure::Status(429).describe(host), attempt + 1);
                        break 'attempts Err(OpenError::RateLimited);
                    }
                    StatusCode::PARTIAL_CONTENT if method != Method::HEAD
                        && byte_range(&response).is_none_or(|span| {
                            response.content_length().is_some_and(|len| span.len() != Some(len))
                        }) => {
                        failures += 1;
                        upstream.source.record(index, Failure::Validator);
                        last = Failure::Validator;
                    }
                    status if status.is_success() => {
                        if attempt > 0 {
                            eprintln!("[media] audio switched host={host} attempt={} elapsed_ms={elapsed_ms} status={}", attempt + 1, status.as_u16());
                        }
                        break 'attempts Ok((response, index));
                    }
                    status => {
                        failures += 1;
                        let failure = Failure::Status(status.as_u16());
                        upstream.source.record(index, failure);
                        eprintln!("[media] audio open failed {} attempt={} elapsed_ms={elapsed_ms}", failure.describe(host), attempt + 1);
                        last = failure;
                    }
                },
            }
        }
        Err(OpenError::Exhausted(last))
    };
    if failures > 0 { upstream.source.add_effort(started); }
    result
}

/// 响应覆盖的字节范围：起始偏移、结束偏移（含）与资源总长度，未知的部分为 None。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: Option<u64>,
    pub total: Option<u64>,
}

impl ByteRange {
    /// 本响应应交付的总字节数；结束位置未知时无法判断是否提前结束。
    fn len(&self) -> Option<u64> {
        self.end.map(|end| end - self.start + 1)
    }
}

/// 解析 `Content-Range: bytes 100-200/300`，总长度未知（`*`）时为 None。
/// 终点早于起点、或不小于总长度的值自相矛盾，按无效处理，之后的字节数计算才能直接使用。
fn parse_content_range(value: &str) -> Option<ByteRange> {
    let (unit, rest) = value.trim().split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") { return None; }
    let (range, total) = rest.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.trim().parse().ok()?;
    let end = end.trim().parse().ok()?;
    let total = if total.trim() == "*" { None } else { Some(total.trim().parse().ok()?) };
    // 后续还要计算末字节的下一偏移，不能允许 end + 1 溢出。
    if end < start || end == u64::MAX || total.is_some_and(|total| end >= total) { return None; }
    Some(ByteRange { start, end: Some(end), total })
}

/// 强 ETag 才能证明两个节点返回的是同一份字节：按 RFC 9110，它是带双引号的不透明字符串。
/// 弱校验器（`W/`）和不合规格式的值都不能作为跨节点拼接的依据。
fn strong_etag(headers: &HeaderMap) -> Option<&HeaderValue> {
    headers.get(http::header::ETAG).filter(|value| {
        value.to_str().is_ok_and(|text| text.len() >= 2 && text.starts_with('"') && text.ends_with('"'))
    })
}

/// 本次响应覆盖的字节范围：206 取 Content-Range，其余取 Content-Length 对应的整份资源。
fn byte_range(response: &reqwest::Response) -> Option<ByteRange> {
    if response.status() == StatusCode::PARTIAL_CONTENT {
        return response.headers().get(http::header::CONTENT_RANGE)?.to_str().ok().and_then(parse_content_range);
    }
    let length = response.content_length()?;
    Some(ByteRange { start: 0, end: length.checked_sub(1), total: Some(length) })
}

/// 一次续传请求的参数：从 `next` 继续读到原始响应的 `end`。
struct ResumeAt {
    next: u64,
    end: Option<u64>,
    total: Option<u64>,
    etag: Option<HeaderValue>,
    deadline: tokio::time::Instant,
    attempt_timeout: Duration,
    /// 本次续传之后还剩的次数。
    resumes_left: u8,
}

/// 校验续传响应能否安全拼接在已交付的数据之后。
fn verify_resume(response: &reqwest::Response, at: &ResumeAt) -> Result<(), Failure> {
    if response.status() != StatusCode::PARTIAL_CONTENT {
        return Err(if response.status().is_success() { Failure::Validator } else { Failure::Status(response.status().as_u16()) });
    }
    let Some(range) = byte_range(response) else { return Err(Failure::Validator); };
    // 返回 200 或起点不一致都说明上游没有按请求的范围回应，绝不能把整段数据接到已有内容之后。
    if range.start != at.next || at.end.is_some_and(|end| range.end.is_some_and(|stop| stop > end)) {
        return Err(Failure::Validator);
    }
    if matches!((at.total, range.total), (Some(expected), Some(actual)) if expected != actual) { return Err(Failure::Validator); }
    // 原响应带强 ETag 时，续传响应必须给出同一个。不同 CDN 后端对同一文件可能给出不同的 ETag，
    // 无法比对时只是放弃拼接，不算节点故障。原响应没有强 ETag 时调用方只向原地址续传。
    if let Some(expected) = &at.etag
        && strong_etag(response.headers()) != Some(expected)
    {
        return Err(Failure::Unverifiable);
    }
    if response.content_length().is_some_and(|len| range.len() != Some(len)) {
        return Err(Failure::Validator);
    }
    Ok(())
}

/// 从断点续传。原地址排第一：同一资源的续传不依赖校验器，瞬时断流重连它通常就够了；
/// 跨节点只有在原响应带强 ETag 时才可能通过一致性校验，没有 ETag 就不向其他节点发注定失败的请求。
async fn resume(upstream: Upstream, current: usize, at: ResumeAt) -> Result<(usize, ByteStream), Option<Failure>> {
    let count = upstream.source.urls.len();
    let others = count.saturating_sub(1) * usize::from(at.etag.is_some());
    let order = std::iter::once(current).chain((current + 1..=current + others).map(|index| index % count));
    let mut revoked = upstream.source.revoked.subscribe();
    let mut last = Failure::Validator;
    let started = tokio::time::Instant::now();
    let result = 'attempts: {
        for index in order {
            if *revoked.borrow() { break 'attempts Err(None); }
            let remaining = at.deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() { break; }
            let range = match at.end { Some(end) => format!("bytes={}-{}", at.next, end), None => format!("bytes={}-", at.next) };
            let mut request = upstream.request(Method::GET, index, Some(HeaderValue::from_str(&range).expect("range header")));
            if let Some(etag) = &at.etag {
                request = request.header(http::header::IF_RANGE, etag.clone());
            }
            let sent = tokio::select! {
                result = tokio::time::timeout(remaining.min(at.attempt_timeout), request.send()) => result,
                _ = revoked.changed() => break 'attempts Err(None),
            };
            let failure = match sent {
                Err(_) | Ok(Err(_)) => Failure::Connect,
                Ok(Ok(response)) => match verify_resume(&response, &at) {
                    Ok(()) => {
                        eprintln!(
                            "[media] audio range resumed host={} offset={} resumes_left={} elapsed_ms={}",
                            upstream.source.host(index), at.next, at.resumes_left, started.elapsed().as_millis()
                        );
                        // 先验证响应头，收到实际数据后再更新首选节点。
                        let stream: ByteStream = Box::pin(response.bytes_stream());
                        break 'attempts Ok((index, stream));
                    }
                    Err(failure) => failure,
                },
            };
            if failure != Failure::Unverifiable { upstream.source.record(index, failure); }
            eprintln!("[media] audio range resume failed {}", failure.describe(upstream.source.host(index)));
            last = failure;
        }
        Err(Some(last))
    };
    // 续传本身就是恢复：无论成败，耗时都计入恢复预算。
    upstream.source.add_effort(started);
    result
}

/// 向下游转发上游响应，断流时在同音轨候选内续传。每个请求独立计数，
/// 因为播放器初始化与拖动进度会同时发出多个 Range 请求。
struct Forward {
    upstream: Upstream,
    /// 当前正在读取的候选地址。
    index: usize,
    body: ByteStream,
    /// 首个成功响应覆盖的字节范围；HEAD、416 或范围无法解析时为 None，此时只转发不续传。
    span: Option<ByteRange>,
    /// 发起本请求时取得的序号，用来判断本请求是否有资格清除更早的断流记录。
    seq: u64,
    etag: Option<HeaderValue>,
    /// 已交付给下游的字节数。
    delivered: u64,
    first_chunk: bool,
    resumes_left: u8,
    resume_budget: Duration,
    resume_deadline: Option<tokio::time::Instant>,
    attempt_timeout: Duration,
    pending: Option<ResumeFuture>,
    /// 最初触发续传的失败原因。
    cause: Failure,
    done: bool,
}

impl Forward {
    /// 还可以向下游交付的字节数；结束位置未知时不设上限。
    fn room(&self) -> Option<u64> {
        let span = self.span?;
        span.end.map(|end| (end - span.start + 1).saturating_sub(self.delivered))
    }

    /// 声明范围已完整交付，正常结束。比断流记录更晚发起的请求走到这里，说明播放已经恢复。
    fn finish(&mut self) {
        self.done = true;
        if let Some(span) = self.span
            && let Some(end) = span.end
            && self.delivered > end - span.start
        {
            self.upstream.source.recovered(self.seq);
        }
    }

    /// 向下游交付一块数据。声明范围就此交付完毕时结束本响应；上游在此时仍多发了数据，
    /// 只把声明的部分交给下游。完整交付必须在最后一字节处判定：带 Content-Length 的响应写出
    /// 最后一块后，HTTP 服务不会再轮询数据流。
    fn push(&mut self, chunk: Bytes) -> Option<<Self as Stream>::Item> {
        let piece = match self.room().filter(|room| *room < chunk.len() as u64) {
            Some(room) => {
                let piece = chunk.slice(..room as usize);
                self.delivered += room;
                self.overrun();
                piece
            }
            None => {
                self.delivered += chunk.len() as u64;
                chunk
            }
        };
        if self.first_chunk && !piece.is_empty() && !self.done {
            self.upstream.source.note_read(self.index);
            self.first_chunk = false;
        }
        if !self.done && self.room() == Some(0) { self.finish(); }
        if piece.is_empty() { None } else { Some(Ok(piece)) }
    }

    /// 上游交付了超出其声明范围的数据：按协议异常处理，只把声明的部分交给下游，不再在它上面拼接。
    fn overrun(&mut self) {
        self.done = true;
        self.upstream.source.record(self.index, Failure::Validator);
        eprintln!(
            "[media] audio upstream overran its declared range {} offset={}",
            Failure::Validator.describe(self.upstream.source.host(self.index)),
            self.span.map_or(0, |span| span.start) + self.delivered
        );
    }

    /// 安排一次续传；返回 false 表示不能或不允许续传。
    fn begin_resume(&mut self, failure: Failure) -> bool {
        self.cause = failure;
        let next = self.span.map_or(0, |span| span.start) + self.delivered;
        // 已覆盖原始请求的末尾：没有缺失的数据，按完成处理。
        if self.span.and_then(|span| span.end).is_some_and(|end| next > end) {
            self.finish();
            return true;
        }
        let budget = self.upstream.source.budget(self.resume_budget);
        let budget_left = self.resume_deadline.is_none_or(|deadline| tokio::time::Instant::now() < deadline);
        if self.resumes_left == 0 || !budget_left || budget.is_zero() || *self.upstream.source.revoked.borrow() {
            return false;
        }
        self.resumes_left -= 1;
        let deadline = *self.resume_deadline.get_or_insert_with(|| tokio::time::Instant::now() + budget);
        self.upstream.source.record(self.index, failure);
        eprintln!(
            "[media] audio stream interrupted {} forwarded_bytes={} offset={next}",
            failure.describe(self.upstream.source.host(self.index)), self.delivered
        );
        self.pending = Some(Box::pin(resume(self.upstream.clone(), self.index, ResumeAt {
            next,
            end: self.span.and_then(|span| span.end),
            total: self.span.and_then(|span| span.total),
            etag: self.etag.clone(),
            deadline,
            attempt_timeout: self.attempt_timeout,
            resumes_left: self.resumes_left,
        })));
        true
    }

    /// 终止数据流并记录异常，交由播放器按时间点恢复。
    fn abort(&mut self, failure: Failure) -> Option<<Self as Stream>::Item> {
        self.done = true;
        self.upstream.source.record(self.index, failure);
        let url = self.upstream.source.urls[self.index].clone();
        let offset = self.span.map_or(0, |span| span.start) + self.delivered;
        self.upstream.source.aborted(Interrupt { url: url.clone(), offset, failure, seq: self.seq });
        eprintln!("[media] audio stream aborted {} offset={offset} forwarded_bytes={}", failure.describe(url.host_str().unwrap_or("?")), self.delivered);
        Some(Err(std::io::Error::other("audio upstream interrupted")))
    }
}

impl Stream for Forward {
    type Item = Result<Bytes, std::io::Error>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            if this.done { return Poll::Ready(None); }
            // 令牌已撤销：不再向下游交付，也不再向上游要数据，静默结束。
            if *this.upstream.source.revoked.borrow() {
                this.done = true;
                return Poll::Ready(None);
            }
            if let Some(pending) = this.pending.as_mut() {
                match pending.as_mut().poll(cx) {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Ok((index, body))) => {
                        this.pending = None;
                        this.index = index;
                        this.body = body;
                        this.first_chunk = true;
                        continue;
                    }
                    Poll::Ready(Err(Some(_))) => {
                        let cause = this.cause;
                        return Poll::Ready(this.abort(cause));
                    }
                    Poll::Ready(Err(None)) => {
                        // 令牌已撤销：静默结束，不记录故障。
                        this.done = true;
                        return Poll::Ready(None);
                    }
                }
            }
            match this.body.as_mut().poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Some(Ok(chunk))) => match this.push(chunk) {
                    Some(item) => return Poll::Ready(Some(item)),
                    None => continue,
                },
                Poll::Ready(Some(Err(_))) => {
                    if !this.begin_resume(Failure::Read) {
                        let cause = this.cause;
                        return Poll::Ready(this.abort(cause));
                    }
                }
                Poll::Ready(None) => {
                    // 已知应交付的长度却没有交付完：按提前结束处理，尝试续传。
                    if this.span.and_then(|span| span.len()).is_some_and(|expected| this.delivered < expected) {
                        if !this.begin_resume(Failure::Truncated) {
                            let cause = this.cause;
                            return Poll::Ready(this.abort(cause));
                        }
                    } else {
                        this.finish();
                        return Poll::Ready(None);
                    }
                }
            }
        }
    }
}

async fn proxy_media(
    State(router): State<MediaRouter>,
    Path((kind, token)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let (token, video) = match kind.as_str() {
        "audio" => (token.as_str(), false),
        "video" => (token.as_str().strip_suffix(".mp4").ok_or(StatusCode::NOT_FOUND)?, true),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let token = Uuid::parse_str(token).map_err(|_| StatusCode::NOT_FOUND)?;
    let source = router.source(&token).ok_or(StatusCode::NOT_FOUND)?;
    if source.video != video { return Err(StatusCode::NOT_FOUND); }
    let seq = source.next_seq.fetch_add(1, Ordering::Relaxed);
    let range = headers.get(http::header::RANGE).cloned();
    let upstream = Upstream { client: router.client.clone(), source };
    let is_head = method == Method::HEAD;

    if video {
        // Media3 omits Range for the initial read. Request a seekable response from the video CDN.
        let range = range.unwrap_or_else(|| HeaderValue::from_static("bytes=0-"));
        let response = upstream.request(method, 0, Some(range)).send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
        if !is_acceptable_upstream(response.status()) { return Err(StatusCode::BAD_GATEWAY); }
        let head = media_head(&response, &upstream.source.context.content_type);
        return head.body(Body::from_stream(response.bytes_stream())).map_err(|_| StatusCode::BAD_GATEWAY);
    }

    let policy = router.policy;
    let (response, index) = match open(&upstream, method.clone(), range, policy.open_attempts, policy.open_budget, policy.attempt_timeout).await {
        Ok(opened) => opened,
        Err(OpenError::Exhausted(failure)) => {
            eprintln!("[media] audio open gave up hosts={} reason={}", upstream.source.urls.len(), failure.label());
            return Err(StatusCode::BAD_GATEWAY);
        }
        Err(error) => return Err(error.into()),
    };
    // HEAD、416 和长度未知的普通响应不续传。非法 206 已在 open 中拒绝。
    let span = if is_head || !response.status().is_success() { None } else { byte_range(&response) };
    let etag = if is_head { None } else { strong_etag(response.headers()).cloned() };
    let first_chunk = !is_head && response.status().is_success();
    let head = media_head(&response, &upstream.source.context.content_type);
    let forward = Forward {
        upstream,
        index,
        body: Box::pin(response.bytes_stream()),
        span,
        seq,
        etag,
        delivered: 0,
        first_chunk,
        resumes_left: if span.is_some() { policy.resumes } else { 0 },
        resume_budget: policy.resume_budget,
        resume_deadline: None,
        attempt_timeout: policy.attempt_timeout,
        pending: None,
        cause: Failure::Read,
        done: false,
    };
    head.body(Body::from_stream(forward)).map_err(|_| StatusCode::BAD_GATEWAY)
}
/// 本地模拟 CDN：脚本化的 HTTP 节点，可按请求序号返回 403、断流、错误的 Range 响应等，
/// 让代理与恢复逻辑可以脱离真实站点做确定性回归。供 media 与 engine 的测试复用。
#[cfg(test)]
pub(crate) mod mock_cdn {
    use reqwest::Url;
    use std::net::TcpListener as StdListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    /// 脚本化的上游节点：每次请求按序号返回预设响应，并记录收到的 Range。
    pub(crate) struct Node {
        addr: std::net::SocketAddr,
        hits: Arc<AtomicUsize>,
        ranges: Arc<Mutex<Vec<String>>>,
        if_ranges: Arc<Mutex<Vec<String>>>,
    }

    #[derive(Clone, Debug)]
    pub(crate) enum Reply {
        /// 完整资源：支持 Range 与 ETag。
        File,
        /// 按范围声明 Content-Length，但只发送指定字节数就断开。
        Truncate(usize),
        /// 分片发送，片间停顿，用于验证数据读取阶段不受响应头等待上限约束。
        Slow { chunk: usize, delay: Duration },
        Status(u16),
        Raw(u16, Vec<(&'static str, String)>, Vec<u8>),
        /// 收下请求后不响应。
        Hang,
        /// 收下请求后立即断开。
        Close,
    }

    pub(crate) type Script = Arc<dyn Fn(u32, Option<(u64, Option<u64>)>) -> Reply + Send + Sync>;

    fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
        head.lines().skip(1).find_map(|line| {
            line.split_once(':').and_then(|(key, value)| key.eq_ignore_ascii_case(name).then_some(value.trim()))
        })
    }

    fn parse_range(value: &str) -> Option<(u64, Option<u64>)> {
        let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
        Some((start.parse().ok()?, if end.is_empty() { None } else { Some(end.parse().ok()?) }))
    }

    async fn read_head(socket: &mut TcpStream) -> Option<String> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = socket.read(&mut chunk).await.ok()?;
            if n == 0 { return None; }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(end) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
                return String::from_utf8(buf[..end].to_vec()).ok();
            }
            if buf.len() > 16 * 1024 { return None; }
        }
    }

    async fn serve(socket: &mut TcpStream, data: &[u8], etag: Option<&str>, head_only: bool, range: Option<(u64, Option<u64>)>, reply: Reply) {
        let len = data.len() as u64;
        let (status, start, end) = match range {
            Some((start, _)) if start >= len => (416, 0, 0),
            Some((start, end)) => (206, start, end.unwrap_or(len - 1).min(len.saturating_sub(1))),
            None => (200, 0, len.saturating_sub(1)),
        };
        let mut response = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n");
        let mut body: Vec<u8> = Vec::new();
        match &reply {
            Reply::Close => return,
            Reply::Hang => { tokio::time::sleep(Duration::from_secs(30)).await; return; }
            Reply::Status(code) => response = format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n"),
            Reply::Raw(code, headers, raw) => {
                response = format!("HTTP/1.1 {code} X\r\nConnection: close\r\n");
                for (key, value) in headers { response.push_str(&format!("{key}: {value}\r\n")); }
                if !headers.iter().any(|(key, _)| key.eq_ignore_ascii_case("content-length")) {
                    response.push_str(&format!("Content-Length: {}\r\n", raw.len()));
                }
                body = raw.clone();
            }
            Reply::File | Reply::Truncate(_) | Reply::Slow { .. } => {
                if status == 416 {
                    response.push_str(&format!("Content-Range: bytes */{len}\r\nContent-Length: 0\r\n"));
                } else {
                    response.push_str(&format!("Accept-Ranges: bytes\r\nContent-Length: {}\r\n", end - start + 1));
                    if let Some(etag) = etag { response.push_str(&format!("ETag: {etag}\r\n")); }
                    if status == 206 { response.push_str(&format!("Content-Range: bytes {start}-{end}/{len}\r\n")); }
                    body = data[start as usize..=end as usize].to_vec();
                    if let Reply::Truncate(sent) = &reply { body.truncate(*sent); }
                }
            }
        }
        response.push_str("\r\n");
        let _ = socket.write_all(response.as_bytes()).await;
        if !head_only {
            if let Reply::Slow { chunk, delay } = &reply {
                let (chunk, delay) = (*chunk, *delay);
                for piece in body.chunks(chunk.max(1)) {
                    tokio::time::sleep(delay).await;
                    if socket.write_all(piece).await.is_err() { return; }
                }
            } else {
                let _ = socket.write_all(&body).await;
            }
        }
        let _ = socket.shutdown().await;
    }

    pub(crate) async fn node(data: Vec<u8>, etag: Option<&'static str>, script: impl Fn(u32, Option<(u64, Option<u64>)>) -> Reply + Send + Sync + 'static) -> Node {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = Arc::new(data);
        let hits = Arc::new(AtomicUsize::new(0));
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let if_ranges = Arc::new(Mutex::new(Vec::new()));
        let script: Script = Arc::new(script);
        tokio::spawn({
            let (data, hits, ranges, if_ranges) = (data.clone(), hits.clone(), ranges.clone(), if_ranges.clone());
            async move {
                while let Ok((mut socket, _)) = listener.accept().await {
                    let (script, data, hits, ranges, if_ranges) = (script.clone(), data.clone(), hits.clone(), ranges.clone(), if_ranges.clone());
                    tokio::spawn(async move {
                        let Some(head) = read_head(&mut socket).await else { return };
                        let head_only = head.starts_with("HEAD ");
                        let raw_range = header(&head, "range").map(str::to_owned);
                        ranges.lock().unwrap().push(raw_range.clone().unwrap_or_default());
                        if_ranges.lock().unwrap().push(header(&head, "if-range").unwrap_or_default().to_owned());
                        let hit = hits.fetch_add(1, Ordering::SeqCst) as u32 + 1;
                        serve(&mut socket, &data, etag, head_only, raw_range.as_deref().and_then(parse_range), script(hit, raw_range.as_deref().and_then(parse_range))).await;
                    });
                }
            }
        });
        Node { addr, hits, ranges, if_ranges }
    }

    impl Node {
        pub(crate) fn url(&self) -> Url { Url::parse(&format!("http://{}/a.m4s", self.addr)).unwrap() }
        pub(crate) fn hit_count(&self) -> usize { self.hits.load(Ordering::SeqCst) }
        pub(crate) fn ranges(&self) -> Vec<String> { self.ranges.lock().unwrap().clone() }
        pub(crate) fn if_ranges(&self) -> Vec<String> { self.if_ranges.lock().unwrap().clone() }
    }

    /// 没有进程监听的端口，模拟连接被拒。
    pub(crate) fn closed_port() -> Url {
        let listener = StdListener::bind("127.0.0.1:0").unwrap();
        Url::parse(&format!("http://{}/a.m4s", listener.local_addr().unwrap())).unwrap()
    }

    pub(crate) fn sample(len: usize) -> Vec<u8> {
        (0..len).map(|index| (index * 7 % 251) as u8).collect()
    }

}

#[cfg(test)]
mod tests {
    use super::mock_cdn::{Node, Reply, closed_port, node, sample};
    use super::*;
    use std::net::TcpListener as StdListener;
    use tokio::net::TcpListener;

    /// 测试用预算：响应头等待缩短，便于覆盖超时与节点切换。
    fn quick_policy() -> Policy {
        Policy { attempt_timeout: Duration::from_millis(300), open_budget: Duration::from_secs(2), resume_budget: Duration::from_secs(2), ..Policy::default() }
    }

    async fn fetch(client: &Client, port: u16, path: &str, range: Option<&str>) -> (u16, HeaderMap, Result<Vec<u8>, String>) {
        let mut request = client.get(format!("http://127.0.0.1:{port}{path}"));
        if let Some(range) = range { request = request.header("range", range); }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response.bytes().await.map(|bytes| bytes.to_vec()).map_err(|error| error.to_string());
        (status, headers, body)
    }

    struct Proxy {
        port: u16,
        /// 与 HTTP 服务共享状态的同一路由，供登记令牌、查询故障与撤销。
        router: MediaRouter,
        client: Client,
    }

    impl Proxy {
        fn start(router: MediaRouter) -> Self {
            let std = StdListener::bind("127.0.0.1:0").unwrap();
            std.set_nonblocking(true).unwrap();
            let port = std.local_addr().unwrap().port();
            let listener = TcpListener::from_std(std).unwrap();
            let shared = router.clone();
            tokio::spawn(async move { axum::serve(listener, router.into_router()).await.unwrap(); });
            Self { port, router: shared, client: Client::new() }
        }

        async fn get(&self, path: &str, range: Option<&str>) -> (u16, HeaderMap, Result<Vec<u8>, String>) {
            fetch(&self.client, self.port, path, range).await
        }

        fn audio(&self, token: Uuid) -> String { format!("/audio/{token}") }
    }

    /// 登记本地节点并启动代理。
    async fn proxy_for(nodes: &[&Node]) -> Proxy {
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        router.register(nodes.iter().map(|node| node.url()).collect()).unwrap();
        Proxy::start(router)
    }

    /// 代理层行为与真实 CDN 无关，登记本地节点地址即可回归。
    fn register(router: &MediaRouter, nodes: &[&Node]) -> Uuid {
        router.register(nodes.iter().map(|node| node.url()).collect()).unwrap()
    }

    fn expect_body(status: u16, headers: &HeaderMap, body: &Result<Vec<u8>, String>, expected: &[u8]) {
        assert_eq!(status, 200, "下游只应看到最终成功的响应");
        assert_eq!(headers.get(http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()), Some("audio/mp4"));
        assert_eq!(body.as_ref().unwrap(), expected, "续传后的字节序列必须无重复、无丢失、无错位");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m01_primary_ok_reads_it_once_without_touching_backups() {
        let data = sample(4096);
        let a = node(data.clone(), None, |_, _| Reply::File).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (status, headers, body) = proxy.get(&proxy.audio(token), None).await;
        expect_body(status, &headers, &body, &data);
        assert_eq!((a.hit_count(), b.hit_count()), (1, 0));
        assert!(proxy.router.outcome(&token).unwrap().failures.is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m02_m03_m04_primary_failures_switch_to_backup() {
        for broken in [Reply::Status(403), Reply::Status(502), Reply::Close] {
            let data = sample(2048);
            let reply = broken.clone();
            let a = node(data.clone(), None, move |_, _| reply.clone()).await;
            let b = node(data.clone(), None, |_, _| Reply::File).await;
            let proxy = proxy_for(&[&a, &b]).await;
            let token = register(&proxy.router, &[&a, &b]);
            let (status, headers, body) = proxy.get(&proxy.audio(token), None).await;
            expect_body(status, &headers, &body, &data);
            assert_eq!((a.hit_count(), b.hit_count()), (1, 1), "{broken:?}");
            assert_eq!(proxy.router.outcome(&token).unwrap().failures.len(), 1);
        }
        // 没有进程监听的端口：连接被拒同样换节点。
        let data = sample(512);
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register(vec![closed_port(), b.url()]).unwrap();
        let proxy = Proxy::start(router);
        let (status, headers, body) = proxy.get(&proxy.audio(token), None).await;
        expect_body(status, &headers, &body, &data);
        assert_eq!(b.hit_count(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m04_unresponsive_primary_is_skipped_within_the_attempt_timeout() {
        let data = sample(1024);
        let a = node(data.clone(), None, |_, _| Reply::Hang).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let started = std::time::Instant::now();
        let (status, headers, body) = proxy.get(&proxy.audio(token), None).await;
        expect_body(status, &headers, &body, &data);
        assert!(started.elapsed() < Duration::from_secs(2), "不应等满默认的连接超时才换节点");
        assert_eq!(a.ranges(), [""]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m05_m06_m07_interruption_resumes_from_delivered_bytes() {
        // (客户端请求范围, 断流前已发送字节数, 期望的续传请求, 期望交付的数据切片)
        // 原始响应是 200 时结束位置来自 Content-Length，续传请求带上同样的结束位置。
        let cases: [(Option<&str>, usize, &str, std::ops::Range<usize>); 3] = [
            (None, 2048, "bytes=2048-4095", 0..4096),
            (Some("bytes=1000-"), 500, "bytes=1500-4095", 1000..4096),
            (Some("bytes=1000-2000"), 400, "bytes=1400-2000", 1000..2001),
        ];
        for (range, sent, resumed, expected) in cases {
            let data = sample(4096);
            let a = node(data.clone(), None, move |hit, _| if hit == 1 { Reply::Truncate(sent) } else { Reply::File }).await;
            let proxy = proxy_for(&[&a]).await;
            let token = register(&proxy.router, &[&a]);
            let (status, _, body) = proxy.get(&proxy.audio(token), range).await;
            assert_eq!(body.as_ref().unwrap(), &data[expected.clone()], "range={range:?}");
            assert_eq!(status, if range.is_some() { 206 } else { 200 });
            assert_eq!(a.ranges(), [range.unwrap_or_default(), resumed]);
            assert!(proxy.router.outcome(&token).unwrap().interrupted.is_none(), "续传成功不应记为异常终止");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m08_m09_m10_bad_resume_responses_are_rejected() {
        let data = sample(200);
        let cases = [
            // 续传请求返回 200（整份资源）：拼接会把文件开头接到已有数据之后。
            Reply::Raw(200, vec![], data.clone()),
            Reply::Raw(206, vec![("content-range", "bytes 0-99/200".into())], data[..100].to_vec()),
            Reply::Raw(206, vec![("content-range", "bytes 100-199/999".into())], data[100..].to_vec()),
        ];
        for bad in cases {
            let label = format!("{bad:?}");
            let a = node(data.clone(), None, move |hit, _| if hit == 1 { Reply::Truncate(100) } else { bad.clone() }).await;
            let proxy = proxy_for(&[&a]).await;
            let token = register(&proxy.router, &[&a]);
            let (status, _, body) = proxy.get(&proxy.audio(token), None).await;
            assert_eq!(status, 200, "响应头已发出，失败只能通过终止数据流表达");
            assert!(body.is_err(), "校验失败必须终止数据流，而不是拼接错误内容：{label}");
            let outcome = proxy.router.outcome(&token).unwrap();
            let interrupt = outcome.interrupted.unwrap_or_else(|| panic!("应记录异常终止：{label}"));
            assert_eq!((interrupt.offset, interrupt.failure), (100, Failure::Read), "记录最初触发续传的原因");
            assert!(outcome.failures.contains(&(a.url(), Failure::Validator)));
            assert_eq!(a.hit_count(), 2, "同一地址不做无意义的重复续传");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m11_cross_node_resume_requires_matching_strong_etag() {
        let data = sample(600);
        // 没有强 ETag：只重连原地址，不向备用节点发注定无法校验的请求；重连失败后交由播放器恢复。
        let a = node(data.clone(), None, |hit, _| if hit == 1 { Reply::Truncate(100) } else { Reply::Status(500) }).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (_, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert!(body.is_err());
        assert_eq!((a.hit_count(), b.hit_count()), (2, 0), "无强 ETag 时不请求备用节点");
        let outcome = proxy.router.outcome(&token).unwrap();
        assert_eq!(outcome.interrupted.unwrap().failure, Failure::Read);

        // ETag 不一致同样拒绝，且不算备用节点的故障。
        let a = node(data.clone(), Some("\"v1\""), |hit, _| if hit == 1 { Reply::Truncate(100) } else { Reply::Status(500) }).await;
        let b = node(data.clone(), Some("\"v2\""), |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (_, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert!(body.is_err());
        assert_eq!((a.hit_count(), b.hit_count()), (2, 1));
        assert!(!proxy.router.outcome(&token).unwrap().failures.iter().any(|(url, _)| *url == b.url()));

        // 强 ETag 一致：原地址重连失败后切到备用节点续传，并带上 If-Range 让服务端一并把关。
        let a = node(data.clone(), Some("\"v1\""), |hit, _| if hit == 1 { Reply::Truncate(100) } else { Reply::Status(500) }).await;
        let b = node(data.clone(), Some("\"v1\""), |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (status, headers, body) = proxy.get(&proxy.audio(token), None).await;
        expect_body(status, &headers, &body, &data);
        assert_eq!((a.hit_count(), b.hit_count()), (2, 1));
        assert_eq!(b.ranges(), ["bytes=100-599"]);
        assert_eq!(b.if_ranges(), ["\"v1\""]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m12_all_candidates_fail_ends_after_bounded_attempts() {
        let data = sample(256);
        let a = node(data.clone(), None, |_, _| Reply::Status(403)).await;
        let b = node(data.clone(), None, |_, _| Reply::Status(404)).await;
        let c = node(data.clone(), None, |_, _| Reply::Status(500)).await;
        let proxy = proxy_for(&[&a, &b, &c]).await;
        let token = register(&proxy.router, &[&a, &b, &c]);
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 502);
        assert_eq!((a.hit_count(), b.hit_count(), c.hit_count()), (1, 1, 1));
        assert_eq!(proxy.router.outcome(&token).unwrap().failures.len(), 3);

        // 限流：不再尝试其他地址。
        let a = node(data.clone(), None, |_, _| Reply::Status(429)).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 502);
        assert_eq!(b.hit_count(), 0, "429 后不应继续换地址重试");

        // 首次打开的尝试次数受策略限制。
        let a = node(data.clone(), None, |_, _| Reply::Status(403)).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let mut limited = MediaRouter::new(Client::new());
        limited.set_policy(Policy { open_attempts: 1, ..quick_policy() });
        let token = limited.register(vec![a.url(), b.url()]).unwrap();
        let proxy = Proxy::start(limited);
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 502);
        assert_eq!(b.hit_count(), 0);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m13_m16_m17_natural_end_416_head_and_video_keep_their_semantics() {
        let data = sample(1024);
        // 正常读到末尾不触发重连。
        let a = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a]).await;
        let token = register(&proxy.router, &[&a]);
        let (status, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!((status, body.unwrap().len(), a.hit_count()), (200, 1024, 1));
        assert!(proxy.router.outcome(&token).unwrap().interrupted.is_none());

        // 416 原样透传，保留范围语义。
        let (status, headers, _) = proxy.get(&proxy.audio(token), Some("bytes=999999-")).await;
        assert_eq!(status, 416);
        assert_eq!(headers.get(http::header::CONTENT_RANGE).and_then(|value| value.to_str().ok()), Some("bytes */1024"));

        // HEAD 只有响应头，不按提前结束处理。
        let response = proxy.client.head(format!("http://127.0.0.1:{}/audio/{token}", proxy.port)).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.headers().get(http::header::CONTENT_LENGTH).and_then(|value| value.to_str().ok()), Some("1024"));

        // 视频预览：没有 Range 时请求 bytes=0-，断流不续传。
        let v = node(data.clone(), None, |hit, _| if hit == 1 { Reply::Truncate(300) } else { Reply::File }).await;
        let video = proxy.router.register_video(v.url(), test_context("video/mp4")).unwrap();
        let path = format!("/video/{video}.mp4");
        let (_, _, body) = proxy.get(&path, None).await;
        assert!(body.is_err());
        assert_eq!((v.hit_count(), v.ranges()), (1, vec!["bytes=0-".to_owned()]));
        let (status, _, body) = proxy.get(&path, Some("bytes=500-")).await;
        assert_eq!((status, body.unwrap().len()), (206, 524));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m14_concurrent_range_requests_track_offsets_independently() {
        let data = sample(4096);
        // 调度可能让第一个请求的续传先于第二个初始请求到达，按范围判断初始请求。
        let a = node(data.clone(), None, |_, range| match range {
            Some((0, None)) => Reply::Truncate(300),
            Some((500, None)) => Reply::Truncate(200),
            _ => Reply::File,
        }).await;
        let proxy = proxy_for(&[&a]).await;
        let token = register(&proxy.router, &[&a]);
        let path = proxy.audio(token);
        let (first, second) = tokio::join!(
            proxy.get(&path, Some("bytes=0-")),
            proxy.get(&path, Some("bytes=500-")),
        );
        assert_eq!(first.2.unwrap(), data[..]);
        assert_eq!(second.2.unwrap(), data[500..]);
        let mut requests = a.ranges();
        requests.sort();
        assert_eq!(requests, ["bytes=0-", "bytes=300-4095", "bytes=500-", "bytes=700-4095"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m15_revoking_the_token_stops_inflight_resume_and_new_requests() {
        let data = sample(1024);
        // 原地址断流后的重连一直不响应：续传在等待响应头时被撤销。
        let a = node(data, None, |hit, _| if hit == 1 { Reply::Truncate(100) } else { Reply::Hang }).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(Policy { attempt_timeout: Duration::from_secs(2), resume_budget: Duration::from_secs(2), ..quick_policy() });
        let token = router.register(vec![a.url()]).unwrap();
        let proxy = Proxy::start(router);
        let task = tokio::spawn({
            let client = proxy.client.clone();
            let path = proxy.audio(token);
            async move { fetch(&client, proxy.port, &path, None).await }
        });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while a.hit_count() < 2 {
            assert!(tokio::time::Instant::now() < deadline, "应先进入续传等待");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let revoked_at = std::time::Instant::now();
        proxy.router.revoke(Some(token));
        let (_, _, body) = tokio::time::timeout(Duration::from_secs(1), task).await.unwrap().unwrap();
        assert!(body.is_err(), "响应头声明了完整长度，数据流提前结束只能以错误表达");
        assert!(revoked_at.elapsed() < Duration::from_secs(1), "撤销后立即结束，不等满响应头超时");
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 404);
        assert!(proxy.router.outcome(&token).is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m18_slow_but_healthy_stream_is_not_cut_by_the_attempt_timeout() {
        let data = sample(1500);
        let a = node(data.clone(), None, |_, _| Reply::Slow { chunk: 500, delay: Duration::from_millis(200) }).await;
        let proxy = proxy_for(&[&a]).await;
        let token = register(&proxy.router, &[&a]);
        let (status, headers, body) = proxy.get(&proxy.audio(token), None).await;
        expect_body(status, &headers, &body, &data);
        assert_eq!(a.hit_count(), 1);
        assert!(proxy.router.outcome(&token).unwrap().interrupted.is_none());
    }

    /// 真实网络回归（手动运行）：
    /// cargo test -p musea_core audio_proxy_live -- --ignored --nocapture
    /// 走真实的「解析 playurl → 登记候选 → 本地代理 → CDN」链路，覆盖此前播放失败的两首合集。
    #[test]
    #[ignore]
    fn audio_proxy_live() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        runtime.block_on(async {
            let client = crate::source::make_client().unwrap();
            for (bvid, cid) in [("BV15nAEzYETi", 36833199198u64), ("BV1Pa6EYKE9z", 27620018038)] {
                let body = client.get(format!("{}/x/player/playurl", crate::source::API))
                    .header("Referer", crate::source::REFERER)
                    .query(&[("bvid", bvid), ("cid", &cid.to_string()), ("fnval", "16")])
                    .send().await.expect("playurl 请求失败").error_for_status().expect("playurl 非 2xx")
                    .text().await.expect("读取 playurl 失败");
                let tracks = crate::source::parse_audio(&body).expect("解析 playurl 失败");
                println!("== {bvid} tracks={}", tracks.len());
                for track in &tracks {
                    println!("   id={:?} bw={} candidates={} hosts=[{}]", track.id, track.bandwidth, track.urls.len(),
                        track.urls.iter().map(|url| url.host_str().unwrap_or("?")).collect::<Vec<_>>().join(","));
                }
                assert!(!tracks.is_empty());
                let first = &tracks[0];
                assert!(first.urls.len() >= 2, "最低码率音轨应有备用地址");
                let mut router = MediaRouter::new(client.clone());
                router.set_policy(quick_policy());
                let token = router.register(first.urls.clone()).unwrap();
                let proxy = Proxy::start(router.clone());
                for range in ["bytes=0-1023", "bytes=1000000-1000063"] {
                    let (status, headers, body) = proxy.get(&proxy.audio(token), Some(range)).await;
                    let bytes = body.expect("通过代理读取失败");
                    println!("   {range} -> {status} len={} content-range={:?} accept-ranges={:?}", bytes.len(),
                        headers.get("content-range").and_then(|value| value.to_str().ok()),
                        headers.get("accept-ranges").and_then(|value| value.to_str().ok()));
                    assert_eq!(status, 206);
                    assert_eq!(headers.get("content-type").and_then(|value| value.to_str().ok()), Some("audio/mp4"));
                    let expected = range.rsplit_once('-').map(|(_, end)| end.parse::<usize>().unwrap() + 1).unwrap_or(0)
                        - range.split_once('=').unwrap().1.split_once('-').unwrap().0.parse::<usize>().unwrap();
                    assert_eq!(bytes.len(), expected);
                }
                let outcome = router.outcome(&token).unwrap();
                println!("   failures={} interrupted={}", outcome.failures.len(), outcome.interrupted.is_some());
                for (url, failure) in &outcome.failures {
                    println!("   失败地址 {} reason={}", url.host_str().unwrap_or("?"), failure.label());
                }
                // 部分节点对 Range 请求回 302（策略不跟随重定向）：代理把它们记为失败并换节点，下游照常读到数据。
                assert!(outcome.interrupted.is_none(), "读到完整范围不应记为异常终止");

                // 逐个候选单独探测：记录哪些地址在当前策略下可直接使用（例如重定向会被拒绝）。
                let mut healthy = Vec::new();
                for url in &first.urls {
                    let mut single = MediaRouter::new(client.clone());
                    single.set_policy(quick_policy());
                    let probe = single.register(vec![url.clone()]).unwrap();
                    let proxy = Proxy::start(single.clone());
                    let (status, _, body) = proxy.get(&proxy.audio(probe), Some("bytes=0-1023")).await;
                    let reason = single.outcome(&probe).unwrap().failures.first().map(|(_, failure)| failure.label()).unwrap_or("-");
                    let (ok, len) = body.map_or((false, 0), |bytes| (true, bytes.len()));
                    println!("   单独探测 {} -> {} bytes={len} reason={}", url.host_str().unwrap_or("?"), status, reason);
                    if status == 206 && ok { healthy.push(url.clone()); }
                }

                // 首个候选不可达时在同一音轨内换节点，下游只看到成功响应。
                // 只带上刚才探测可用的地址：返回 302 的地址会占掉首次连接的尝试次数。
                assert!(!healthy.is_empty(), "至少应有一个可直接使用的候选");
                let mut failover = MediaRouter::new(client.clone());
                failover.set_policy(quick_policy());
                let mut urls = vec![closed_port()];
                urls.extend(healthy);
                let probe = failover.register(urls).unwrap();
                let proxy = Proxy::start(failover.clone());
                let (status, _, body) = proxy.get(&proxy.audio(probe), Some("bytes=0-1023")).await;
                let bytes = body.expect("换节点后应能读到数据");
                println!("   首个候选不可达 -> {status} len={} failures={}", bytes.len(), failover.outcome(&probe).unwrap().failures.len());
                assert_eq!(status, 206);
                assert_eq!(bytes.len(), 1024);
            }
        });
    }

    #[test]
    fn token_register_lookup_revoke() {
        let r = MediaRouter::new(reqwest::Client::new());
        let url = Url::parse("https://cdn.bilivideo.com/a.m4s").unwrap();
        let backup = Url::parse("https://mcdn.bilivideo.cn/a.m4s").unwrap();
        assert!(r.register(vec![]).is_err());
        let token = r.register(vec![url.clone(), backup.clone()]).unwrap();
        assert_eq!(r.lookup(&token), Some((url.clone(), false)));
        assert!(r.url(12345, token).contains(&token.to_string()));
        let state = r.source(&token).unwrap();
        r.revoke(Some(token));
        assert!(*state.revoked.borrow(), "没有接收者时撤销标记也必须写入");
        assert_eq!(r.lookup(&token), None);
        assert_eq!(r.outcome(&token), None);
        r.revoke(None); // 无令牌撤销不 panic
        let video = r.register_video(url.clone(), test_context("video/mp4")).unwrap();
        assert_eq!(r.lookup(&video), Some((url, true)));
        assert_eq!(r.video_url(12345, video), format!("http://127.0.0.1:12345/video/{video}.mp4"));
    }

    #[test]
    fn accepts_200_206_416_only() {
        assert!(is_acceptable_upstream(StatusCode::OK));
        assert!(is_acceptable_upstream(StatusCode::PARTIAL_CONTENT));
        assert!(is_acceptable_upstream(StatusCode::RANGE_NOT_SATISFIABLE));
        assert!(!is_acceptable_upstream(StatusCode::FORBIDDEN));
        assert!(!is_acceptable_upstream(StatusCode::INTERNAL_SERVER_ERROR));
    }

    /// 合成响应的 body 长度需与 Content-Length 一致：reqwest 从 body 的长度提示读取它。
    fn response(status: StatusCode, headers: &[(&str, &str)]) -> reqwest::Response {
        let mut builder = http::response::Builder::new().status(status);
        for (name, value) in headers { builder = builder.header(*name, *value); }
        let length = headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.parse::<usize>().ok()).unwrap_or(0);
        reqwest::Response::from(builder.body(vec![0u8; length]).unwrap())
    }

    #[test]
    fn parses_content_range_and_strong_etags() {
        let range = |start: u64, end: u64, total: Option<u64>| Some(ByteRange { start, end: Some(end), total });
        assert_eq!(parse_content_range("bytes 100-200/300"), range(100, 200, Some(300)));
        assert_eq!(parse_content_range("bytes 0-1/*"), range(0, 1, None));
        assert_eq!(parse_content_range("bytes 0-18446744073709551615/*"), None);
        assert_eq!(parse_content_range("items 0-1/3"), None);
        // 终点早于起点、或不小于总长度：自相矛盾，按无效处理，避免后续字节数计算出错。
        assert_eq!(parse_content_range("bytes 5-3/3"), None);
        assert_eq!(parse_content_range("bytes 0-3/3"), None);
        let strong = response(StatusCode::OK, &[("etag", "\"abc\""), ("content-length", "10")]);
        let weak = response(StatusCode::OK, &[("etag", "W/\"abc\""), ("content-length", "10")]);
        let unquoted = response(StatusCode::OK, &[("etag", "abc"), ("content-length", "10")]);
        let ranged = response(StatusCode::PARTIAL_CONTENT, &[("content-range", "bytes 4-8/10"), ("content-length", "5")]);
        assert_eq!(strong_etag(strong.headers()).and_then(|value| value.to_str().ok()), Some("\"abc\""));
        assert_eq!(strong_etag(weak.headers()), None);
        assert_eq!(strong_etag(unquoted.headers()), None, "不带引号的值不是合法的实体标签，不能作为拼接依据");
        assert_eq!(byte_range(&strong), range(0, 9, Some(10)));
        assert_eq!(byte_range(&ranged), range(4, 8, Some(10)));
        assert_eq!(byte_range(&response(StatusCode::PARTIAL_CONTENT, &[])), None);
    }

    #[test]
    fn resume_verification_checks_range_total_and_identity() {
        let resume_at = |etag: Option<HeaderValue>| ResumeAt {
            next: 100,
            end: Some(199),
            total: Some(200),
            etag,
            deadline: tokio::time::Instant::now() + Duration::from_secs(1),
            attempt_timeout: Duration::from_secs(1),
            resumes_left: 1,
        };
        let at = resume_at(Some(HeaderValue::from_static("\"v1\"")));
        let good = response(StatusCode::PARTIAL_CONTENT, &[("content-range", "bytes 100-199/200"), ("etag", "\"v1\""), ("content-length", "100")]);
        assert_eq!(verify_resume(&good, &at), Ok(()));
        // 缺少 Content-Range、长度与范围不符：节点没有正确支持 Range。
        assert_eq!(verify_resume(&response(StatusCode::PARTIAL_CONTENT, &[("etag", "\"v1\"")]), &at), Err(Failure::Validator));
        // 弱 ETag 不能证明是同一份字节，但不代表节点有问题。
        assert_eq!(verify_resume(&response(StatusCode::PARTIAL_CONTENT, &[("content-range", "bytes 100-199/200"), ("etag", "W/\"v1\"")]), &at), Err(Failure::Unverifiable));
        assert_eq!(verify_resume(&response(StatusCode::PARTIAL_CONTENT, &[("content-range", "bytes 100-199/200"), ("etag", "\"v1\""), ("content-length", "50")]), &at), Err(Failure::Validator));
        assert_eq!(verify_resume(&response(StatusCode::FORBIDDEN, &[]), &at), Err(Failure::Status(403)));
        // 原响应没有强 ETag：只向原地址续传，按 HTTP 语义视为同一资源。
        let plain = response(StatusCode::PARTIAL_CONTENT, &[("content-range", "bytes 100-199/200"), ("content-length", "100")]);
        assert_eq!(verify_resume(&plain, &resume_at(None)), Ok(()));
        // 原响应有强 ETag 而续传响应没有或不同：只是无法验证，不是节点故障。
        assert_eq!(verify_resume(&plain, &at), Err(Failure::Unverifiable));
        let other = response(StatusCode::PARTIAL_CONTENT, &[("content-range", "bytes 100-199/200"), ("etag", "\"other\""), ("content-length", "100")]);
        assert_eq!(verify_resume(&other, &at), Err(Failure::Unverifiable));
    }

    /// 下游只读一小段就逐块取数据的辅助。
    async fn next_chunk(stream: &mut ByteStream) -> Option<reqwest::Result<Bytes>> {
        std::future::poll_fn(|cx| stream.as_mut().poll_next(cx)).await
    }

    /// 发出响应头与首段数据后保持连接、不再发送的上游；对端关闭时报告时刻。
    async fn stalling_upstream(head: &'static [u8], first: Vec<u8>) -> (Url, tokio::sync::oneshot::Receiver<()>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url: Url = format!("http://{}/a.m4s", listener.local_addr().unwrap()).parse().unwrap();
        let (closed, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = socket.read(&mut buf).await;
            let _ = socket.write_all(head).await;
            let _ = socket.write_all(&first).await;
            // 等对端关闭：那一刻说明代理已经放弃这条上游连接。
            loop {
                match socket.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            let _ = closed.send(());
        });
        (url, rx)
    }

    /// 只发出一次的上游：按 `head` 回应 `body` 后关闭，不带 Content-Length。
    async fn one_shot_upstream(head: String, body: Vec<u8>) -> Url {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url: Url = format!("http://{}/a.m4s", listener.local_addr().unwrap()).parse().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = socket.read(&mut buf).await;
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(&body).await;
        });
        url
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m19_revoking_during_playback_stops_a_later_resume() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::sync::Notify;
        // 正常播放期间 watch 通道没有接收者，撤销标记也必须写入；否则之后断流时还会去续传已撤销的源。
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream: Url = format!("http://{}/a.m4s", listener.local_addr().unwrap()).parse().unwrap();
        let released = Arc::new(Notify::new());
        tokio::spawn({
            let released = released.clone();
            async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                socket.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-4095/4096\r\nContent-Length: 4096\r\nETag: \"v1\"\r\n\r\n").await.unwrap();
                socket.write_all(&sample(1024)).await.unwrap();
                released.notified().await;
            }
        });
        let data = sample(4096);
        let backup = node(data, Some("\"v1\""), |_, _| Reply::File).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register(vec![upstream, backup.url()]).unwrap();
        let proxy = Proxy::start(router);
        let response = proxy.client.get(format!("http://127.0.0.1:{}/audio/{token}", proxy.port)).send().await.unwrap();
        let mut stream: ByteStream = Box::pin(response.bytes_stream());
        assert_eq!(next_chunk(&mut stream).await.unwrap().unwrap().len(), 1024);
        assert_eq!(router_source_receivers(&proxy.router, &token), 0, "正常播放期间没有撤销监听者");
        proxy.router.revoke(Some(token));
        released.notify_one();
        let mut tail = Vec::new();
        let mut failed = false;
        while let Some(item) = next_chunk(&mut stream).await {
            match item {
                Ok(bytes) => tail.extend_from_slice(&bytes),
                Err(_) => { failed = true; break; }
            }
        }
        assert_eq!(backup.hit_count(), 0, "撤销后断流不应再向任何节点续传");
        assert!(tail.is_empty());
        assert!(failed, "撤销后数据流以提前结束告终");
    }

    /// 测试辅助：令牌上撤销通道的接收者数量（撤销前调用）。
    fn router_source_receivers(router: &MediaRouter, token: &Uuid) -> usize {
        router.source(token).map(|state| state.revoked.receiver_count()).unwrap_or(0)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m20_downstream_disconnect_releases_a_stalled_upstream() {
        // 上游已返回响应头和首段数据后不再发送；下游（切歌后被销毁的播放器）断开时，代理必须立即放弃上游。
        let (upstream, closed) = stalling_upstream(
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-1048575/1048576\r\nContent-Length: 1048576\r\n\r\n",
            vec![7u8; 65536],
        ).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register(vec![upstream]).unwrap();
        let proxy = Proxy::start(router);
        let response = proxy.client.get(format!("http://127.0.0.1:{}/audio/{token}", proxy.port)).send().await.unwrap();
        let mut stream: ByteStream = Box::pin(response.bytes_stream());
        let mut got = 0usize;
        while got < 65536 {
            match next_chunk(&mut stream).await {
                Some(Ok(bytes)) => got += bytes.len(),
                _ => break,
            }
        }
        let dropped_at = std::time::Instant::now();
        drop(stream);
        let released = tokio::time::timeout(Duration::from_secs(2), closed).await.ok().and_then(|inner| inner.ok());
        assert!(released.is_some(), "下游断开后代理应放弃上游连接");
        assert!(dropped_at.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m21_contradictory_content_range_is_rejected() {
        // Content-Range 起点大于终点：不做任何字节数推算，不续传，也不 panic。
        let head = "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Range: bytes 5000-1000/10000\r\n\r\n".to_owned();
        let upstream = one_shot_upstream(head, vec![0u8; 3]).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register(vec![upstream.clone()]).unwrap();
        let proxy = Proxy::start(router);
        let (status, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 502);
        assert!(body.unwrap().is_empty());
        let outcome = proxy.router.outcome(&token).unwrap();
        assert!(outcome.interrupted.is_none());
        assert_eq!(outcome.failures, vec![(upstream, Failure::Validator)]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m22_later_requests_start_from_the_node_that_answered() {
        // 首节点不响应、备用节点正常：换节点成功后，之后的请求（例如每次拖动）不应再先等首节点超时。
        let data = sample(4096);
        let a = node(Vec::new(), None, |_, _| Reply::Hang).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (_, _, first) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(first.unwrap(), data);
        let started = std::time::Instant::now();
        let (status, _, second) = proxy.get(&proxy.audio(token), Some("bytes=1024-2047")).await;
        assert_eq!((status, second.unwrap().len()), (206, 1024));
        assert!(started.elapsed() < Duration::from_millis(200), "第二个请求直接命中可用节点");
        assert_eq!((a.hit_count(), b.hit_count()), (1, 2));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn completion_order_does_not_override_newer_reads() {
        let router = MediaRouter::new(Client::new());
        let url = Url::parse("https://cdn.bilivideo.com/test").unwrap();
        let token = router.register(vec![url.clone()]).unwrap();
        let state = router.source(&token).unwrap();
        let abort = |seq| state.aborted(Interrupt { seq, url: url.clone(), offset: 1, failure: Failure::Read });
        state.recovered(2);
        abort(1);
        assert!(router.outcome(&token).unwrap().interrupted.is_none());
        abort(5);
        abort(3);
        state.recovered(4);
        assert_eq!(router.outcome(&token).unwrap().interrupted.unwrap().seq, 5);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m23_interrupt_is_cleared_only_by_a_newer_complete_read() {
        let data = sample(4096);
        // 第 1 次请求断流且重连失败；之后 HEAD、416 以及更早发起、晚完成的请求都不能清除断流记录。
        let a = node(data.clone(), None, |hit, _| match hit {
            1 => Reply::Truncate(100),
            2 => Reply::Status(500),
            _ => Reply::File,
        }).await;
        let proxy = proxy_for(&[&a]).await;
        let token = register(&proxy.router, &[&a]);
        let (_, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert!(body.is_err());
        assert!(proxy.router.outcome(&token).unwrap().interrupted.is_some());

        let response = proxy.client.head(format!("http://127.0.0.1:{}/audio/{token}", proxy.port)).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let (status, _, _) = proxy.get(&proxy.audio(token), Some("bytes=999999-")).await;
        assert_eq!(status, 416);
        assert!(proxy.router.outcome(&token).unwrap().interrupted.is_some(), "HEAD 与 416 不能证明播放已恢复");

        // 更早发起的请求晚完成：这条慢请求在断流之前就已发出（序号更小），它完成不代表断掉的数据流已恢复。
        // 用一个独立的令牌复现：请求 X（序号 0）慢速完整，请求 Y（序号 1）断流。
        let slow = node(data.clone(), None, move |hit, _| match hit {
            1 => Reply::Slow { chunk: 512, delay: Duration::from_millis(40) },
            2 => Reply::Truncate(100),
            3 => Reply::Status(500),
            _ => Reply::File,
        }).await;
        let proxy = proxy_for(&[&slow]).await;
        let token = register(&proxy.router, &[&slow]);
        let path = proxy.audio(token);
        let older = tokio::spawn({
            let (client, path) = (proxy.client.clone(), path.clone());
            async move { fetch(&client, proxy.port, &path, None).await }
        });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while slow.hit_count() == 0 {
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let (_, _, newer) = proxy.get(&path, Some("bytes=0-")).await;
        assert!(newer.is_err());
        let _ = older.await.unwrap();
        assert!(proxy.router.outcome(&token).unwrap().interrupted.is_some(), "更早发起的请求完成不能清除更晚的断流");

        // 比断流更晚发起、且完整送达声明范围的请求才说明播放已恢复。
        let (status, _, body) = proxy.get(&proxy.audio(token), Some("bytes=0-")).await;
        assert_eq!(status, 206);
        assert!(body.is_ok());
        assert!(proxy.router.outcome(&token).unwrap().interrupted.is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m24_successful_resume_moves_the_preferred_node() {
        let data = sample(600);
        let a = node(data.clone(), Some("\"v1\""), |hit, _| if hit == 1 { Reply::Truncate(100) } else { Reply::Status(500) }).await;
        let b = node(data.clone(), Some("\"v1\""), |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (status, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!((status, body.unwrap().len()), (200, 600));
        assert_eq!((a.hit_count(), b.hit_count()), (2, 1));
        // 续传是在 b 上完成的：之后的请求直接从 b 开始。
        let (status, _, body) = proxy.get(&proxy.audio(token), Some("bytes=0-99")).await;
        assert_eq!((status, body.unwrap().len()), (206, 100));
        assert_eq!((a.hit_count(), b.hit_count()), (2, 2));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m25_data_beyond_the_declared_range_is_clipped() {
        // 上游声明 bytes 0-99，却发了 150 字节且不带 Content-Length：只把声明的 100 字节交给下游，并记为协议异常。
        let head = "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Range: bytes 0-99/1000\r\n\r\n".to_owned();
        let upstream = one_shot_upstream(head, sample(150)).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register(vec![upstream.clone()]).unwrap();
        let proxy = Proxy::start(router);
        let (status, _, body) = proxy.get(&proxy.audio(token), Some("bytes=0-")).await;
        assert_eq!(status, 206);
        assert_eq!(body.unwrap(), sample(100));
        assert_eq!(proxy.router.outcome(&token).unwrap().failures, vec![(upstream, Failure::Validator)]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m26_recovery_effort_is_recorded_and_the_round_deadline_bounds_waits() {
        let data = sample(256);
        // 换节点花掉的时间属于恢复，要报给 Engine。
        let a = node(Vec::new(), None, |_, _| Reply::Hang).await;
        let b = node(data.clone(), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 200);
        assert!(proxy.router.outcome(&token).unwrap().recovery_spent >= Duration::from_millis(250));

        // 自动恢复登记的令牌带有本轮截止时间：单次等待不得超过它。
        let a = node(Vec::new(), None, |_, _| Reply::Hang).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(Policy { attempt_timeout: Duration::from_secs(2), ..quick_policy() });
        let token = router.register_until(vec![a.url()], Some(std::time::Instant::now() + Duration::from_millis(150)), test_context("audio/mp4")).unwrap();
        let proxy = Proxy::start(router);
        let started = std::time::Instant::now();
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 502);
        assert!(started.elapsed() < Duration::from_secs(1), "等待被本轮截止时间截断");

        // 播放器就绪后解除截止时间，之后的请求只受默认预算约束。
        let c = node(data, None, |_, _| Reply::File).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register_until(vec![c.url()], Some(std::time::Instant::now() + Duration::from_millis(100)), test_context("audio/mp4")).unwrap();
        let proxy = Proxy::start(router);
        tokio::time::sleep(Duration::from_millis(150)).await;
        let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!(status, 502, "截止时间已过：不再等待");
        assert_eq!(c.hit_count(), 0);
        proxy.router.release_deadline(Some(token));
        let (status, _, body) = proxy.get(&proxy.audio(token), None).await;
        assert_eq!((status, body.unwrap().len()), (200, 256));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn head_does_not_select_a_node_before_a_body_is_read() {
        let a = node(sample(32), None, |_, _| Reply::Status(500)).await;
        let b = node(sample(32), None, |_, _| Reply::File).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        let head = proxy.client.head(format!("http://127.0.0.1:{}/audio/{token}", proxy.port)).send().await.unwrap();
        assert!(head.status().is_success());
        assert_eq!(proxy.get(&proxy.audio(token), None).await.2.unwrap(), sample(32));
        assert_eq!(a.hit_count(), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m27_416_does_not_mark_a_node_as_preferred() {
        // 节点有响应但只回 416，不等于能提供媒体数据；之后的请求仍按原顺序尝试。
        let a = node(Vec::new(), None, |_, _| Reply::Status(403)).await;
        let b = node(Vec::new(), None, |_, _| Reply::Raw(416, vec![("Content-Range", "bytes */0".into())], Vec::new())).await;
        let proxy = proxy_for(&[&a, &b]).await;
        let token = register(&proxy.router, &[&a, &b]);
        for _ in 0..2 {
            let (status, _, _) = proxy.get(&proxy.audio(token), None).await;
            assert_eq!(status, 416);
        }
        assert_eq!((a.hit_count(), b.hit_count()), (2, 2));
    }

    /// 不带 Accept-Ranges 的 206 响应，正文为请求范围内的数据。
    fn ranged_reply(data: Arc<Vec<u8>>) -> impl Fn(u32, Option<(u64, Option<u64>)>) -> Reply + Send + Sync + 'static {
        move |_, range| {
            let start = range.map_or(0, |(start, _)| start);
            let total = data.len();
            Reply::Raw(206, vec![("Content-Type", "application/octet-stream".into()), ("Content-Range", format!("bytes {start}-{}/{total}", total - 1))], data[start as usize..].to_vec())
        }
    }

    /// 上游对 206 没有声明 Range 支持时，代理为音频与视频补上 Accept-Ranges。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn m28_partial_responses_declare_accept_ranges_for_audio_and_video() {
        let data = Arc::new(sample(1024));
        let audio = node(Vec::new(), None, ranged_reply(data.clone())).await;
        let mut router = MediaRouter::new(Client::new());
        router.set_policy(quick_policy());
        let token = router.register(vec![audio.url()]).unwrap();
        let proxy = Proxy::start(router);
        let (status, headers, _) = proxy.get(&proxy.audio(token), Some("bytes=0-")).await;
        assert_eq!(status, 206);
        assert_eq!(headers.get(http::header::ACCEPT_RANGES).and_then(|value| value.to_str().ok()), Some("bytes"));
        assert_eq!(headers.get(http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()), Some("audio/mp4"));

        let video = node(Vec::new(), None, ranged_reply(data)).await;
        let token = proxy.router.register_video(video.url(), test_context("video/mp4")).unwrap();
        let (status, headers, _) = proxy.get(&format!("/video/{token}.mp4"), Some("bytes=0-")).await;
        assert_eq!(status, 206);
        assert_eq!(headers.get(http::header::ACCEPT_RANGES).and_then(|value| value.to_str().ok()), Some("bytes"), "视频 206 同样声明支持 Range");
        assert_eq!(headers.get(http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()), Some("video/mp4"));
    }
}
