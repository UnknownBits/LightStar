use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::json;

use crate::error::{ApiError, ApiResult};

/// 云服务 PostgreSQL（PostgREST 数据面）的最小客户端。
///
/// 数据面路径固定为 `/.cloud/database/rest/{table}`，凭据是应用的 publishable key，
/// 通过 `x-wb-webapp-access-key` 请求头传递。这个 key 只保存在服务端（`.env`），
/// 不会进入前端产物。
#[derive(Clone)]
pub struct Db {
    http: reqwest::Client,
    base: String,
    key: String,
}

impl Db {
    pub fn new(base: String, key: String) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("构建 HTTP 客户端失败");
        Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            key,
        }
    }

    fn url(&self, table: &str) -> String {
        format!("{}/.cloud/database/rest/{}", self.base, table)
    }

    async fn handle(&self, resp: reqwest::Response) -> ApiResult<serde_json::Value> {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if status.is_success() {
            if text.trim().is_empty() {
                return Ok(serde_json::Value::Null);
            }
            return serde_json::from_str(&text)
                .map_err(|e| ApiError::internal(format!("解析数据库响应失败：{e}")));
        }

        let parsed: serde_json::Value =
            serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
        let code = parsed
            .get("code")
            .and_then(|c| c.as_str())
            .unwrap_or_default()
            .to_string();
        let message = parsed
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("数据库请求失败")
            .to_string();

        tracing::warn!(%status, %code, %message, "云数据库返回错误");

        if code.contains("23505") {
            return Err(ApiError::conflict("该记录已存在"));
        }
        if code.contains("42P01") {
            return Err(ApiError::internal("数据表不存在，请先完成初始化"));
        }
        if code.contains("42501") {
            return Err(ApiError::internal("数据库权限不足"));
        }
        Err(ApiError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            "database_error",
            message,
        ))
    }

    fn net(err: reqwest::Error) -> ApiError {
        ApiError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            "network_error",
            format!("无法连接云数据库：{err}"),
        )
    }

    /// 查询多行。
    pub async fn select<T: DeserializeOwned>(
        &self,
        table: &str,
        query: Vec<(String, String)>,
    ) -> ApiResult<Vec<T>> {
        let mut req = self
            .http
            .get(self.url(table))
            .header("x-wb-webapp-access-key", &self.key);
        if !query.is_empty() {
            req = req.query(&query);
        }
        let value = self.handle(req.send().await.map_err(Self::net)?).await?;
        serde_json::from_value(value)
            .map_err(|e| ApiError::internal(format!("解析查询结果失败：{e}")))
    }

    /// 插入并返回写入的行。
    pub async fn insert<T: DeserializeOwned>(
        &self,
        table: &str,
        rows: serde_json::Value,
    ) -> ApiResult<Vec<T>> {
        let value = self
            .handle(
                self.http
                    .post(self.url(table))
                    .header("x-wb-webapp-access-key", &self.key)
                    .header("Prefer", "return=representation")
                    .json(&rows)
                    .send()
                    .await
                    .map_err(Self::net)?,
            )
            .await?;
        serde_json::from_value(value)
            .map_err(|e| ApiError::internal(format!("解析写入结果失败：{e}")))
    }

    /// 按条件更新并返回受影响的行。
    pub async fn update<T: DeserializeOwned>(
        &self,
        table: &str,
        query: Vec<(String, String)>,
        patch: serde_json::Value,
    ) -> ApiResult<Vec<T>> {
        let value = self
            .handle(
                self.http
                    .patch(self.url(table))
                    .header("x-wb-webapp-access-key", &self.key)
                    .header("Prefer", "return=representation")
                    .query(&query)
                    .json(&patch)
                    .send()
                    .await
                    .map_err(Self::net)?,
            )
            .await?;
        serde_json::from_value(value)
            .map_err(|e| ApiError::internal(format!("解析更新结果失败：{e}")))
    }

    /// 按条件删除。
    pub async fn delete(&self, table: &str, query: Vec<(String, String)>) -> ApiResult<()> {
        self.handle(
            self.http
                .delete(self.url(table))
                .header("x-wb-webapp-access-key", &self.key)
                .query(&query)
                .send()
                .await
                .map_err(Self::net)?,
        )
        .await?;
        Ok(())
    }
}

/// PostgREST 的等值过滤表达式：`eq.` 前缀。
pub fn eq(value: impl AsRef<str>) -> String {
    format!("eq.{}", value.as_ref())
}

pub fn json_patch(pairs: Vec<(&str, serde_json::Value)>) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (k, v) in pairs {
        map.insert(k.to_string(), v);
    }
    serde_json::Value::Object(map)
}

pub fn body(pairs: Vec<(&str, serde_json::Value)>) -> serde_json::Value {
    json!([json_patch(pairs)])
}
