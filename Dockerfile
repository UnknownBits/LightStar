# syntax=docker/dockerfile:1
#
# LightStar 生产镜像：前端静态产物 + 后端二进制，单容器即可对外服务。
#
# 构建：
#   docker build -t lightstar:local .
# 运行（必须提供 DATABASE_URL）：
#   docker run --rm -p 8080:8080 \
#     -e DATABASE_URL='postgres://...' \
#     -e RP_ID=example.com -e RP_ORIGIN=https://example.com \
#     -e COOKIE_SECURE=true lightstar:local
#
# 注意：镜像内不包含任何密钥；DATABASE_URL / REDIS_URL 等一律运行时注入。

# ---------------------------------------------------------------- 前端
FROM node:22-bookworm-slim AS frontend
WORKDIR /build/front

# 先只装依赖，利用层缓存：源码变动时不需要重装 node_modules
COPY front/package.json front/package-lock.json ./
RUN npm ci

COPY front/ ./
# 走完整构建（含 vue-tsc 类型检查），类型错误不应进入生产镜像
RUN npm run build

# ---------------------------------------------------------------- 后端
FROM rust:1-bookworm AS backend
# 限制并行编译数，避免在内存较小的构建环境（如 Docker Desktop 默认 2GB）中 OOM
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
WORKDIR /build/server

# 先用空 main 编译依赖，源码变动时只重编本 crate
COPY server/Cargo.toml server/Cargo.lock ./
RUN mkdir -p src \
 && echo 'fn main() {}' > src/main.rs \
 && cargo build --release --locked \
 && rm -rf src

# migrations/ 必须一起复制：sqlx::migrate! 在编译期嵌入迁移脚本
COPY server/ ./
RUN touch src/main.rs && cargo build --release --locked

# ---------------------------------------------------------------- 运行时
FROM debian:bookworm-slim AS runtime

# ca-certificates：出站 TLS（Redis rediss / 未来外部服务）
# curl：供 HEALTHCHECK 使用
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin lightstar

WORKDIR /app
COPY --from=backend /build/server/target/release/lightstar-server /usr/local/bin/lightstar-server
COPY --from=frontend /build/front/dist /app/dist

# 容器内必须监听 0.0.0.0，否则端口映射不生效
ENV HOST=0.0.0.0 \
    PORT=8080 \
    DIST_DIR=/app/dist \
    RUST_LOG=info,tower_http=warn

USER lightstar
EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=3s --start-period=15s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/api/health" || exit 1

ENTRYPOINT ["/usr/local/bin/lightstar-server"]
