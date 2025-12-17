# ============================================
# 阶段 1: 构建前端
# ============================================
FROM node:20-alpine AS frontend-builder

WORKDIR /app/frontend

# 复制前端依赖文件
COPY frontend/package.json frontend/package-lock.json* ./

# 安装依赖
RUN npm install

# 复制前端源码
COPY frontend/ ./

# 构建前端
RUN npm run build

# ============================================
# 阶段 2: 构建后端
# ============================================
FROM rust:1.83-bookworm AS backend-builder

WORKDIR /app

# 安装构建依赖
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# 复制 Cargo 配置文件
COPY Cargo.toml Cargo.lock* ./
COPY backend/Cargo.toml ./backend/

# 创建一个虚拟的 main.rs 用于缓存依赖
RUN mkdir -p backend/src && \
    echo "fn main() {}" > backend/src/main.rs

# 预编译依赖（利用 Docker 缓存）
RUN cargo build --release --package mdict-server && \
    rm -rf backend/src

# 复制实际源码
COPY backend/src ./backend/src

# 重新编译（只编译业务代码）
RUN touch backend/src/main.rs && \
    cargo build --release --package mdict-server

# ============================================
# 阶段 3: 运行时镜像
# ============================================
FROM debian:bookworm-slim AS runtime

WORKDIR /app

# 安装运行时依赖
RUN apt-get update && apt-get install -y \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# 从构建阶段复制二进制文件
COPY --from=backend-builder /app/target/release/mdict-server /app/mdict-server

# 从前端构建阶段复制静态文件
COPY --from=frontend-builder /app/frontend/dist /app/frontend/dist

# 复制配置文件
COPY mdict-config.toml /app/mdict-config.toml

# 创建词典目录
RUN mkdir -p /app/content

# 暴露端口
EXPOSE 5248

# 设置环境变量
ENV RUST_LOG=info

# 运行服务
CMD ["./mdict-server"]
