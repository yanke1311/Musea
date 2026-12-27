# Musea 音乐接口依赖

基于 crates.io 的 `netease-qq-music-api 0.1.0`（MIT，上游 AstronW/netease-qq-music-api，提交 `11d8c5c0e23fb74169292516592b5efe9ac59540`）。依赖源码通过根目录 Cargo.toml 的 patch 使用，不修改全局 Cargo 缓存。

本地差异限于登录链路。保留平台业务码和 HTTP 状态，在网易云已确认但会话不完整时区分缺少登录会话和缺少校验字段，提供当前授权尝试的固定 HTTPS 入口。链接包含短期授权参数，不能写入诊断、缓存或日志。

更新上游时优先移除已有等价实现的补丁。运行 Rust 工作区测试，另可单独运行 `authorization_links_are_scoped_to_the_current_attempt` 忽略测试检查真实服务创建和轮询，不完成任何账号登录。
