//! 根账户（super）的启动引导与密码重置。

use crate::auth;
use crate::db::Db;
use crate::redis_conn;
use crate::repo;
use crate::session::SessionStore;

/// 幂等的启动引导：只在系统还没有 super 时创建或提升账户。
pub async fn ensure_super(db: &Db, super_email: Option<&str>) -> anyhow::Result<()> {
    let super_exists = repo::super_user_id(db)
        .await
        .map_err(|err| anyhow::anyhow!(err.message))?
        .is_some();
    if super_exists {
        tracing::info!("super 账户已存在，跳过根账户引导");
        return Ok(());
    }

    match super_email {
        None => {
            tracing::warn!("未配置 SUPER_EMAIL：系统没有 super 账户，权限管理接口将无人可用")
        }
        Some(email) => {
            // 只有真的要创建时才做一次 Argon2（约百毫秒级开销）。
            let password = auth::generate_password();
            let hash =
                auth::hash_password(&password).map_err(|err| anyhow::anyhow!(err.message))?;
            let outcome = repo::ensure_bootstrap_super(db, Some(email), &hash)
                .await
                .map_err(|err| anyhow::anyhow!(err.message))?;
            match outcome.outcome {
                repo::SuperBootstrapOutcome::Created => {
                    println!("=== LightStar 初始根账户 ===");
                    println!("邮箱：{email}");
                    println!("初始密码：{password}");
                    println!("请立即保存；该密码只显示这一次。");
                    println!("忘记后可在服务器执行 `lightstar-server reset-password` 重置。");
                    tracing::warn!(%email, "已创建 super 账户，初始密码已打印到标准输出");
                }
                repo::SuperBootstrapOutcome::Promoted => {
                    tracing::info!(%email, "已将现有账户提升为 super（密码保持不变）");
                }
                repo::SuperBootstrapOutcome::AlreadyExists => {
                    tracing::info!("super 账户已存在，跳过创建");
                }
                repo::SuperBootstrapOutcome::NotConfigured => {
                    tracing::warn!("未配置 SUPER_EMAIL，未创建 super 账户");
                }
                repo::SuperBootstrapOutcome::AccountNotEligible => tracing::warn!(
                    %email,
                    "该账户未激活或邮箱未验证，未提升为 super"
                ),
            }
        }
    }
    Ok(())
}

/// `lightstar-server reset-password`：重置 super 账户密码并退出。
///
/// 只认 super，不接受任何参数：一旦允许指定邮箱，它就变成了
/// "任意账户改密后门"，而这条命令只需要存在于服务器本机上。
pub async fn reset_super_password_command() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .map_err(|_| anyhow::anyhow!("缺少环境变量 DATABASE_URL（PostgreSQL 连接串）"))?;
    let db = Db::connect(&database_url)
        .await
        .map_err(|err| anyhow::anyhow!("连接 PostgreSQL 失败（DATABASE_URL）：{err}"))?;

    let password = auth::generate_password();
    let hash = auth::hash_password(&password).map_err(|err| anyhow::anyhow!(err.message))?;

    match repo::reset_super_password(&db, &hash)
        .await
        .map_err(|err| anyhow::anyhow!(err.message))?
    {
        Some((id, email)) => {
            // 重置密码属于安全事件：吊销该账户全部会话，逼使用新密码重新登录。
            if let Some(url) = std::env::var("REDIS_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
            {
                match redis_conn::connect(&url).await {
                    Ok(conn) => {
                        let sessions = SessionStore::redis(conn);
                        match sessions.revoke_user(&id).await {
                            Ok(count) => tracing::info!(revoked = count, "已吊销 super 的全部会话"),
                            Err(err) => tracing::error!(%err.message, "吊销会话失败"),
                        }
                    }
                    Err(err) => tracing::warn!(%err, "连接 Redis 失败，未吊销既有会话"),
                }
            } else {
                tracing::warn!("未配置 REDIS_URL，会话在进程内存中；重启服务后旧会话自然失效");
            }

            println!("=== super 账户密码已重置 ===");
            println!("邮箱：{email}");
            println!("新密码：{password}");
            println!("该密码只显示这一次。");
            Ok(())
        }
        None => anyhow::bail!("系统中不存在 super 账户，无法重置"),
    }
}
