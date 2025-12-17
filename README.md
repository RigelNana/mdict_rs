# MDict-RS

一个高性能的 MDict 词典服务器，使用 Rust 后端 + React 前端构建。

## 特性

- 🦀 **Rust 后端** - 高性能、低内存占用
- ⚛️ **React 前端** - 现代化 UI，使用 TypeScript + shadcn/ui
- 📚 **多词典支持** - 同时加载多个 MDX/MDD 词典
- 🔍 **即时搜索** - 自动补全、模糊匹配
- 📝 **历史记录** - 查询历史管理与导出
- 🌙 **深色模式** - 护眼夜间模式

## 快速开始

### 前置要求

- Rust 1.70+ (安装: https://rustup.rs)
- Node.js 18+ (安装: https://nodejs.org)
- pnpm (推荐) 或 npm

### 安装依赖

```bash
# 后端
cd backend
cargo build --release

# 前端
cd frontend
pnpm install
```

### 运行开发服务器

```bash
# 终端 1: 启动后端
cd backend
cargo run

# 终端 2: 启动前端
cd frontend
pnpm dev
```

访问 http://localhost:3000

### 生产构建

```bash
# 构建后端
cd backend
cargo build --release

# 构建前端
cd frontend
pnpm build
```

## 项目结构

```
mdict-rs/
├── backend/                # Rust 后端
│   ├── src/
│   │   ├── api/           # API 路由
│   │   ├── core/          # MDX/MDD 解析核心
│   │   ├── db/            # 数据库操作
│   │   └── service/       # 业务逻辑
│   └── Cargo.toml
├── frontend/               # React 前端
│   ├── src/
│   │   ├── api/           # API 客户端
│   │   ├── components/    # UI 组件
│   │   ├── hooks/         # React Hooks
│   │   ├── pages/         # 页面组件
│   │   └── stores/        # 状态管理
│   └── package.json
├── content/                # 词典目录 (放置 .mdx/.mdd 文件)
└── mdict-config.toml      # 配置文件
```

## 配置

编辑 `mdict-config.toml`:

```toml
# 服务端口
port = 5248

# 词典目录
mdict_dir = "content"

# 是否启用缓存
cache_enabled = true

# 缓存大小 (MB)
cache_size_mb = 100
```

或使用环境变量:

```bash
MDICT_PORT=5248
MDICT_DIR=/path/to/dictionaries
MDICT_CACHE_ENABLED=true
```

## API 接口

| 端点 | 方法 | 描述 |
|------|------|------|
| `/api/search/:word` | GET | 搜索所有词典 |
| `/api/suggest/:prefix` | GET | 获取搜索建议 |
| `/api/dictionaries` | GET | 列出所有词典 |
| `/api/dict/:uuid/lookup/:word` | GET | 在指定词典中查询 |
| `/api/dict/:uuid/resource/*path` | GET | 获取词典资源 |
| `/api/history` | GET | 获取历史记录 |
| `/api/history` | DELETE | 清空历史记录 |
| `/api/history/export` | GET | 导出历史为 CSV |

## 技术栈

### 后端
- Axum - Web 框架
- Tokio - 异步运行时
- rusqlite - SQLite 数据库
- flate2/minilzo - 压缩解压
- memmap2 - 内存映射文件
- lru - LRU 缓存

### 前端
- React 18 + TypeScript
- Vite - 构建工具
- Tailwind CSS + shadcn/ui - UI 组件
- TanStack Query - 数据获取
- Zustand - 状态管理
- React Router v6 - 路由

## 许可证

MIT License
