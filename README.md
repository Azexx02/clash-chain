<h1 align="center">
  <img src="./src-tauri/icons/icon.png" alt="Clash Chain" width="128" />
  <br>
  Clash Chain
</h1>

<h3 align="center">
面向固定出口场景的链式出站代理桌面客户端（基于 Tauri 2 + Rust + Mihomo）
</h3>

<p align="center">
  <a href="./README.md">简体中文</a> ·
  <a href="./docs/README_en.md">English</a>
</p>

---

## 项目简介

**Clash Chain** 基于 [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) 的 Rust 后端运行时底座，重构了面向“**固定落地出口 + 自动最优前驱中继链路**”的核心引擎与前端控制台。

传统代理客户端往往只管理单一订阅中的单个节点；而在需要固定住宅/静态出口 IP 的业务场景中，用户通常希望保持**落地出口身份严格稳定**，同时在入口节点或骨干网络出现抖动、劣化时，自动切换或降级更优的 **0 跳 / 1 跳 / 2 跳** 前驱中继路径。Clash Chain 将拓扑生成、多订阅融合、三层路由流水线、故障归因、吞吐测速与预算保护完整下沉至独立的 Rust 核心 crate，确保状态单一可信与强安全边界。

---

## 核心特性（Chain-Outbound 能力）

- **固定出口身份边界与 Fail-Closed 安全阻断**
  - 所有固定出口均编译为受管独立选择器 `_co.<exitId>.sel`，绝不自动跨出口漂移。
  - 第 1 层业务强锁引用的固定出口若缺失或离线，按 `Fail-Closed` 默认编译为 `REJECT`，杜绝流量静默泄露出非预期 IP。
  - 每次选路切换前强制校验证据出口 IP；一旦发生 IP 漂移立即转入 `Frozen` 冻结状态并暂停切流。
- **只读多订阅资产池与特征指纹重绑**
  - 保持外部订阅配置只读，通过“协议 + 服务器 + 端口 + 核心凭据”指纹跨订阅改名无感重绑节点对象，并统一收敛所有代理至受管 `_co.` 命名空间。
- **可视化泳道 DAG 链式工作台**
  - 基于 `@xyflow/react` 构建入口中继池 / 可选二级中继 / 固定出口泳道画布，严格执行前向无环（DAG）校验，支持手动 `0 跳`直连、`1 跳`中继与 `2 跳`两级接力链路生成及候选剪枝。
- **三层确定性路由流水线与 Mode 2A / Mode 2B**
  - **第 1 层**：高优先级业务强锁声明（域名 / IP-CIDR / 进程 → 固定出口或 `REJECT`）。
  - **第 2 层（Mode 2A / Mode 2B）**：支持内置普通流量分流规则（Mode 2A），也兼容完整导入主订阅原生 `select` 策略组与 `rule-providers`（Mode 2B），并通过 `exclude-filter: ^_co\.` 防止健康探针或链式隐藏路径污染用户手动/自动组。
  - **第 3 层**：兜底策略（`ChainExit` / `Direct` / 主订阅策略组 / `Reject`），配合统一 `redir-host` 纯净托管 DNS 与独立的全局（`GLOBAL`）模式旁路告警。
- **L1 手动两阶段漏斗扫描 & 故障归因**
  - 支持对任意固定出口发起两阶段诊断（Stage 1 HTTP 204 并发测延与 `Detour` 绕路剪枝 + 直连失败过桥豁免；Stage 2 Top-12 去 TTFB 流式吞吐测试与出口 IP 核验），支持运行中取消与一键应用。
  - 常驻 Guard 引擎支持跨入口域故障归因（`RelayEntry` vs `ExitUnreachable`）、断路器退避以及手动主路冷却后的连续 3 轮健康回切。
- **L2 动态活跃集、每日预算账本与 Ranker 引擎**
  - 自动收敛当前被第 1 层强锁、Mode 2A 默认策略或 Mode 2B 主组实际选中的活跃出口（$\mathcal{A} = \mathcal{A}_{\text{static}} \cup \mathcal{A}_{\text{layer2B}}$），未启用及退选出口自动进入彻底零探测 `Dormant` 状态。
  - 内置按 UTC 零点重置的双层每日吞吐探测预算账本（默认单出口 `50 MB/日`、全局 `80 MB/日`），超预算自动降级为仅 HTTP 204 保活（`DegradedGuard`）。
  - 支持 `4~5` 条短名单与探索位保留、`K = 2` 连续胜出滞回切换、`900s` 冷却及 `1h -> 2h -> 4h` 探测退避、`Auto2Hop -> Auto1Hop` 85% 回迁，以及近实时虚拟化连接归属审计表。

---

## 继承的底层运行时能力

在全新链式出站架构之外，Clash Chain 完整保留了经过长期验证的底层客户端基础设施：

- **Rust + Tauri 2 高性能桌面架构**：Rust Workspace 模块化设计，Specta 自动生成 TypeScript / Rust IPC 强类型契约。
- **内置 Mihomo (Clash.Meta) 内核**：支持 `verge-mihomo` 与 `Alpha` 内核切换、Sidecar 模式及 Windows/macOS/Linux 系统特权服务（`clash-verge-service`）托管启动。
- **系统代理与虚拟网卡**：支持系统代理接管、系统代理守卫（Guard）及 `TUN` 虚拟网卡模式。
- **轻量简洁 UI 与多主题**：基于 React 19 + Tailwind CSS v4 + shadcn/Radix UI 构建，支持浅色 / 深色 / 跟随系统主题及桌面托盘控制。

---

## 目录结构概览

```text
clash-chain/
├── crates/
│   ├── chain-outbound/      # 核心链式出站域模型、DAG、编译器、Guard、Ranker 与预算账本
│   └── clash-verge-*/       # 继承的基础设施支持 crate（日志、限流、草稿事务、系统信息等）
├── src-tauri/               # Tauri 2 主进程、mihomo 生命周期、特权服务 IPC 与精简桥接层
├── src/                     # React 19 + TypeScript 前端界面（首页、链式工作台、分流、订阅、审计、设置）
├── scripts/                 # prebuild 二进制拉取、Specta 契约校验、架构边界检查脚本
└── docs/                    # 英文说明与资源文档
```

---

## 开发与校验

环境要求：Node.js LTS、`pnpm`（`12.x`）、Rust toolchain（见 `rust-toolchain.toml`）及对应平台的 **Tauri 2** 构建依赖。

```shell
# 1. 安装前端依赖
pnpm i

# 2. 拉取 Mihomo 内核、GeoData 与服务组件（国内网络可按需设置 GITHUB_PROXY 镜像前缀）
pnpm run prebuild

# 3. 启动桌面开发环境（独立 .dev 应用数据目录隔离，安全不影响正式环境配置）
pnpm dev
```

常用全量校验与打包命令：

```shell
# 跨端契约、代码格式、类型检查、Lint、架构边界与单测
pnpm gen:contract --check
pnpm format:check
pnpm typecheck
pnpm lint
pnpm arch:check
pnpm knip:check
pnpm test

# Rust 工作区检查、Clippy 严格门禁与全量单测/集成测试
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features clash-verge/clippy -- -D warnings
cargo test --workspace --features clash-verge/clippy

# 快速本地打包（产物输出为 clash-chain / clash-chain.exe 及对应平台安装包）
pnpm build:fast
```

---

## 致谢

Clash Chain 的底层运行时与系统适配基础设施借鉴并受益于以下优秀开源项目：

- [clash-verge-rev/clash-verge-rev](https://github.com/clash-verge-rev/clash-verge-rev)：成熟稳健的 Tauri 2 + Mihomo 跨平台客户端底座。
- [zzzgydi/clash-verge](https://github.com/zzzgydi/clash-verge)：Clash Verge 初代 Tauri 客户端先驱。
- [MetaCubeX/mihomo](https://github.com/MetaCubeX/mihomo)：核心网络隧道与规则引擎。
- [tauri-apps/tauri](https://github.com/tauri-apps/tauri)：轻量安全的跨平台桌面应用框架。
- [vitejs/vite](https://github.com/vitejs/vite)：高性能现代前端构建工具链。

---

## 隐私与开源协议

- **隐私政策**：Clash Chain 不收集任何用户遥测数据，订阅、指纹、规则与探测记录均仅保留在本地设备。详情参见 [PRIVACY.md](./PRIVACY.md)。
- **开源协议**：本项目遵循 **GPL-3.0-only** 协议发布，详情参见 [LICENSE](./LICENSE)。
