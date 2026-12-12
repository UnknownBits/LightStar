//! 共享 Redis 连接。
//!
//! `ConnectionManager` 内部会按需重连，且 `clone` 很轻：会话存储与
//! WebAuthn 挑战存储共用同一个管理器，不必各开一条连接。

use redis::aio::ConnectionManager;

/// 建立并验活一个 Redis 连接管理器。
pub async fn connect(url: &str) -> anyhow::Result<ConnectionManager> {
    let client = redis::Client::open(url)?;
    let mut conn = client.get_connection_manager().await?;
    let pong: String = redis::cmd("PING").query_async(&mut conn).await?;
    anyhow::ensure!(pong.eq_ignore_ascii_case("PONG"), "Redis PING 返回异常");
    Ok(conn)
}
