//! PostgreSQL 连接池。
//!
//! 数据库地址由 `DATABASE_URL` 提供，仅保存在服务端 `.env`，前端不接触任何连接信息。
//! 启动时会先真正建立连接并执行一次查询，失败则拒绝启动，避免带着坏配置对外服务。

use std::time::Duration;

use sqlx::postgres::{PgPool, PgPoolOptions};

#[derive(Clone)]
pub struct Db {
    pool: PgPool,
}

impl Db {
    pub async fn connect(url: &str) -> anyhow::Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .min_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(url)
            .await?;

        // `connect` 成功只代表握手完成，再执行一次查询确认凭据和库都可用。
        sqlx::query("SELECT 1").execute(&pool).await?;

        Ok(Self { pool })
    }

    /// 执行内置迁移，启动时保证表结构存在。
    pub async fn migrate(&self) -> anyhow::Result<()> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}
