//! 数据访问层（Repository）。
//!
//! 按领域拆分到子模块；调用方统一使用 `repo::xxx`，无需关心具体文件。
//! 所有 SQL 都集中在本层，HTTP 层不直接接触数据库。

mod audit;
mod authorization;
mod follows;
mod friends;
mod mail;
mod notes;
mod oauth;
mod passkeys;
mod post_categories;
mod post_comments;
mod posts;
mod users;

pub use audit::*;
pub use authorization::*;
pub use follows::*;
pub use friends::*;
pub use mail::*;
pub use notes::*;
pub use oauth::*;
pub use passkeys::*;
pub use post_categories::*;
pub use post_comments::*;
pub use posts::*;
pub use users::*;

// 这些 sqlx 0.9 要求 SQL 来源是 &'static str 或被标记为已审计的动态字符串。
// 本层的 format! 只拼接子模块内部的常量（列名/表名），不含任何外部输入，
// 因此用 sql() 显式声明"已人工审计、无注入风险"。
pub(crate) fn sql(s: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::models::AccountStatus;
    use serde_json::json;
    use uuid::Uuid;

    /// 需要真实 PostgreSQL 的集成测试（会建一个临时用户并在结束时删除）：
    /// `LIGHTSTAR_TEST_DATABASE_URL=postgres://... cargo test repo:: -- --nocapture`
    #[tokio::test]
    async fn passkey_binary_storage_and_audit() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_DATABASE_URL") else {
            eprintln!("跳过 PostgreSQL 测试：未设置 LIGHTSTAR_TEST_DATABASE_URL");
            return;
        };
        let db = Db::connect(&url).await.expect("连接测试数据库失败");
        db.migrate().await.expect("执行迁移失败");

        // 迁移 0002 的核心承诺：公钥以二进制存储。
        let data_type: String = sqlx::query_scalar(
            "SELECT data_type FROM information_schema.columns
             WHERE table_name = 'user_passkeys' AND column_name = 'public_key'",
        )
        .fetch_one(db.pool())
        .await
        .expect("user_passkeys.public_key 列不存在");
        assert_eq!(data_type, "bytea", "public_key 必须是 BYTEA");

        let email = format!("repo-test-{}@example.com", Uuid::new_v4());
        let user = create_user(&db, &email, "repo-test", None).await.unwrap();

        // 新注册账户默认未验证；历史账户由迁移置为 active。
        assert_eq!(user.status, AccountStatus::Unverified.as_str());
        assert_eq!(
            authorization_snapshot(&db, &user.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            AccountStatus::Unverified
        );
        sqlx::query("UPDATE app_users SET status = 'active' WHERE id = $1::uuid")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        assert_eq!(
            authorization_snapshot(&db, &user.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            AccountStatus::Active
        );

        // 含 0x00 / 0xff 的字节序列，用来证明 BYTEA 往返无损。
        let cose = vec![0xa1u8, 0x01, 0x02, 0x03, 0xff, 0x00];
        let aaguid = Uuid::new_v4().to_string();
        let credential_id = format!("cred-{}", Uuid::new_v4());
        let row = insert_passkey(
            &db,
            NewPasskey {
                id: &credential_id,
                user_id: &user.id,
                label: "集成测试密钥",
                public_key: &cose,
                alg: -7,
                sign_count: 0,
                transports: Some("usb"),
                aaguid: Some(aaguid.clone()),
                backup_eligible: true,
                backup_state: false,
            },
        )
        .await
        .unwrap()
        .expect("首次插入应返回行");

        assert_eq!(row.public_key, cose, "BYTEA 往返必须无损");
        assert_eq!(row.alg, -7);
        assert_eq!(row.aaguid.as_deref(), Some(aaguid.as_str()));
        assert_eq!(row.backup_eligible, Some(true));
        assert_eq!(row.backup_state, Some(false));

        // 重复凭证 ID 走 ON CONFLICT DO NOTHING，不得覆盖已有记录。
        let duplicate = insert_passkey(
            &db,
            NewPasskey {
                id: &credential_id,
                user_id: &user.id,
                label: "重复密钥",
                public_key: b"overwrite",
                alg: -257,
                sign_count: 9,
                transports: None,
                aaguid: None,
                backup_eligible: false,
                backup_state: true,
            },
        )
        .await
        .unwrap();
        assert!(duplicate.is_none(), "重复插入应返回 None");
        let unchanged = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(unchanged.public_key, cose);
        assert_eq!(unchanged.label, "集成测试密钥");

        // 登录时应刷新计数器与备份状态
        update_passkey(&db, &row.id, 3, Some(true)).await.unwrap();
        let reread = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(reread.sign_count, 3);
        assert_eq!(reread.backup_state, Some(true));

        // 计数器是单调高水位：0 和更小的值都不能覆盖已存计数。
        update_passkey(&db, &row.id, 0, None).await.unwrap();
        update_passkey(&db, &row.id, 2, None).await.unwrap();
        let reread = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(reread.sign_count, 3, "计数器不得回退");
        assert_eq!(reread.backup_state, Some(true), "None 应保持原备份状态");

        // 并发落库乱序时，GREATEST 仍应保留最大值。
        let (first, second) = tokio::join!(
            update_passkey(&db, &row.id, 11, None),
            update_passkey(&db, &row.id, 4, None),
        );
        first.unwrap();
        second.unwrap();
        let reread = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(reread.sign_count, 11, "乱序更新必须保留高水位");

        // 审计写入
        audit(
            &db,
            Some(&user.id),
            AUDIT_PASSKEY_REGISTERED,
            Some(&row.id),
            json!({ "label": "集成测试密钥" }),
        )
        .await
        .unwrap();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_logs WHERE actor_id = $1 AND event = $2",
        )
        .bind(&user.id)
        .bind(AUDIT_PASSKEY_REGISTERED)
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(count, 1);

        // 清理：审计表没有外键，需要手动删；用户删除会级联清掉凭证。
        sqlx::query("DELETE FROM audit_logs WHERE actor_id = $1 OR target_id = $1")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        assert!(delete_user(&db, &user.id).await.unwrap());
        assert!(passkey_by_id(&db, &credential_id).await.unwrap().is_none());
    }

    /// 账户状态变更审计由数据库触发器统一落库：
    /// 应用层带操作者上下文，直接 SQL 修改也留痕。
    #[tokio::test]
    async fn account_status_changes_are_audited() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_DATABASE_URL") else {
            eprintln!("跳过 PostgreSQL 测试：未设置 LIGHTSTAR_TEST_DATABASE_URL");
            return;
        };
        let db = Db::connect(&url).await.expect("连接测试数据库失败");
        db.migrate().await.expect("执行迁移失败");

        let email = format!("repo-test-{}@example.com", Uuid::new_v4());
        let user = create_user(&db, &email, "repo-test", None).await.unwrap();
        assert_eq!(user.status, AccountStatus::Unverified.as_str());

        // 应用层路径：传入操作者，触发器记录 app 来源。
        assert!(mark_email_verified(&db, &user.id, Some(&user.id))
            .await
            .unwrap());

        let (actor, detail): (Option<String>, serde_json::Value) = sqlx::query_as(
            "SELECT actor_id, detail FROM audit_logs
             WHERE target_id = $1 AND event = $2 ORDER BY id DESC LIMIT 1",
        )
        .bind(&user.id)
        .bind(AUDIT_ACCOUNT_STATUS_CHANGED)
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(actor.as_deref(), Some(user.id.as_str()));
        assert_eq!(detail["from"], "unverified");
        assert_eq!(detail["to"], "active");
        assert_eq!(detail["source"], "app");

        // 直接 SQL 路径：没有应用上下文时仍记录，actor 为空、来源为 database。
        sqlx::query("UPDATE app_users SET status = 'disabled' WHERE id = $1::uuid")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        let (actor, detail): (Option<String>, serde_json::Value) = sqlx::query_as(
            "SELECT actor_id, detail FROM audit_logs
             WHERE target_id = $1 AND event = $2 ORDER BY id DESC LIMIT 1",
        )
        .bind(&user.id)
        .bind(AUDIT_ACCOUNT_STATUS_CHANGED)
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert!(actor.is_none());
        assert_eq!(detail["from"], "active");
        assert_eq!(detail["to"], "disabled");
        assert_eq!(detail["source"], "database");

        // 状态没有实际变化时不应产生审计记录。
        sqlx::query("UPDATE app_users SET status = 'disabled' WHERE id = $1::uuid")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_logs WHERE target_id = $1 AND event = $2",
        )
        .bind(&user.id)
        .bind(AUDIT_ACCOUNT_STATUS_CHANGED)
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(count, 2);

        sqlx::query("DELETE FROM audit_logs WHERE actor_id = $1 OR target_id = $1")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        assert!(delete_user(&db, &user.id).await.unwrap());
    }
}
