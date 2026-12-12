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
  <a href="./docs/README_en.md">English</a> ·
  <a href="https://github.com/Azexx02/clash-chain/releases/">Releases 下载</a>
</p>

---

## 下载与发布

- **官方发布页（GitHub Releases）**：<https://github.com/Azexx02/clash-chain/releases/>
- 独立应用标识 `io.github.clash-chain.clash-chain`、独立配置数据目录与系统服务命名空间（`clash-chain-service`、`chain-mihomo`、`Clash Chain Auto Launch`），支持与原版 Clash Verge 并行安装与运行。

---

## 项目简介

**Clash Chain** 基于 [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) 的 Rust 后端运行时底座，构建了独立核心库 `crates/chain-outbound` 与配套前端控制台，专为“**固定落地出口 + 自动最优前驱中继链路**”场景打造。

在需要固定住宅/静态出口 IP 的业务场景中，用户要求**落地出口身份严格锁定**，同时希望入口节点或骨干链路抖动劣化时能够自动切换或恢复更优的 **0 跳 / 1 跳 / 2 跳** 前驱中继路径。Clash Chain 将多订阅融合、DAG 拓扑校验、确定性分流编译、4 槽并发探测、多轮故障切换与救援、周期延迟复优、L3 时空先验与预算保护完整下沉至 Rust 核心引擎，保证单一可信状态与强安全边界。

---

## 核心特性（v1.1）

- **固定出口身份边界与 Fail-Closed 安全阻断**
  - 所有固定出口编译为受管独立选择器 `_co.<exitId>.sel`，绝不跨出口自动漂移。
  - **专属规则**支持按域名、IP-CIDR、**本地运行进程选择器 / 浏览程序文件**及内置服务包优先强锁至固定出口、自定义代理组、订阅分流组、普通节点或 `REJECT`；目标缺失或离线按 `Fail-Closed` 默认编译为 `REJECT` 防泄漏。
  - 每次选路切换前强校验出口 IP；检测到真实出口端异常或基线 IP 漂移时立即转入 `Frozen` 冻结状态。
- **只读多订阅资产池、特征指纹重绑与两级节点排除**
  - 保持外部订阅/本地配置只读（支持剔除不需要的节点并随时在「订阅资产池」恢复），支持改名后按特征指纹无感重绑。
  - **两级独立排除语义**：工作台节点资产池中的排除仅影响后续拖入画板的节点包（抽屉可恢复，不影响首页与已拖入节点包）；订阅资产池的移除则隐藏于首页、节点资产池与新建代理组。
  - 支持在资产池新建与编辑**自定义代理组**（`select` / `url-test` / `fallback` / `load-balance`），与首页默认出站、系统托盘菜单及分流规则全面打通。
- **多拓扑组泳道画布与首页实时观测**
  - 支持创建、切换、重命名与删除多个**拓扑组（Topology Groups）**，同组共享中继池与前段连线，同时支持按出口独立开关统一/分级中继（2 跳）。
  - 支持四向智能接点、**优先路线（金色） / 自定义备选（蓝色） / 自动优选（绿色）** 三色区分与“动效虚线（当前生效）/ 实线（其余手动）”状态表达；工作台顶部与出口卡片实时展示当前生效线路及 RTT 延迟。
  - **首页监控与多级进程审计**：内置实时 IP 信息卡、1 分钟内核实时内存与流量统计卡，以及结合 Mihomo 连接信息与操作系统进程表的实时连接归属审计表。
- **确定性规则引擎：专属规则 → 常规分流 → 首页默认出口**
  - **专属规则（Pinned Rules）**：最高优先级，支持「**选择进程**」快速匹配运行中/联网中进程或本地可执行程序文件，并按需开启 `Fail-Closed`。
  - **常规分流（Routine Rules）**：按**拦截 → 直连 → 代理分流 → 国内域名兜底**四阶段确定性编译，涵盖：
    - **基础规则（Base Rules）**：内置仅限确认国内服务域名（不含易误判海外流量的 `GEOIP,CN`），支持逐行编辑与独立「**快捷添加**」表单弹窗（支持选取直连、拦截、固定出口、代理组与节点及进程选择器）；
    - **社区规则集（Rule Sets）**：原生接入 Mihomo `rule-providers`，内置 MetaCubeX `.mrs` 精选目录与自定义链接，支持周期同步与手动立即刷新；
    - **订阅规则（Subscription Rules）**：从导入订阅安全提取直连、拦截与分流组规则，默认关闭、按需启用，并提供可筛选规则明细预览弹窗；
    - **自定义直连 / 拦截**与纯净托管 `redir-host` DNS（彻底剥离第三方订阅自带 `dns:`，支持自定义 DNS 覆写）。
  - **首页与全局模式隔离**：首页默认出站与系统托盘同步支持固定出口、自定义代理组、普通节点与直连切换，`mode: global` 下自动隔离并提示旁路告警。
- **4 槽并发探测、5 项择优升级与多波次故障救援**
  - **4 槽并发探测池与快速收敛**：冷启动与扫描使用多探测入站槽位并发探测健康出口（降权 `127.0.0.1` 回环占位节点），结合入口域聚类抽样与 L3 先验排序实现早停收敛；运行期后台每 15 分钟按“至少提升 20ms 且 20%”阈值无扰复优。
  - **多波次异构入口故障救援**：当线路不可达时优先跨入口域与更广候选集发起多波次救援并自动切换至可达路线，避免单点入口波动误冻结，将 `Frozen` 严格保留给已确认的出口侧不可达或基线 IP 漂移。
  - **L1 漏斗扫描、L2 预算与 L3 时空先验**：两阶段漏斗扫描支持自动跳过冗余 Stage 0、去 TTFB 流式吞吐测速与实时取消；保留动态活跃集零探测休眠、`50 MB/日/出口` + `80 MB/日/全局` 预算账本、`TimeSlot × envFingerprint`（含网络级时区锚点）EWMA 历史先验与跨入口出口瓶颈识别。

---

## 继承的底层运行时能力

- **Rust + Tauri 2 桌面架构**：Rust Workspace 模块化设计，Specta 自动生成 TypeScript / Rust IPC 强类型契约。
- **独立解耦内核与服务**：内置独立可执行 `chain-mihomo` / `chain-mihomo-alpha` Core 与本地 Vendor 化 `clash-chain-service` 特权服务，支持 TUN 虚拟网卡与系统代理守卫。
- **多主题与多语言桌面集成**：React 19 + Tailwind CSS v4 + shadcn/Radix UI、浅色/深色/跟随系统主题、中英文切换及与主界面语言同步的系统托盘菜单。

---

## 目录结构概览

```text
clash-chain/
├── crates/
│   ├── chain-outbound/             # 核心链式出站模型、DAG、编译器、Guard、Ranker、L3 历史与探测引擎
│   ├── clash-verge-service-ipc/    # 本地隔离的 clash-chain-service 特权服务 IPC crate
│   └── clash-verge-*/              # 基础设施支持 crate（日志、限流、草稿事务、i18n、系统信息等）
├── src-tauri/                      # Tauri 2 主进程、独立 chain-mihomo 生命周期、进程识别与精简 IPC 层
├── src/                            # React 19 + TypeScript 前端界面（首页、拓扑工作台、分流、订阅、审计、设置）
├── scripts/                        # prebuild 资源拉取、Specta 契约校验、架构边界检查脚本
└── docs/                           # 英文 README 等说明文档
```

---

## 开发与校验

环境要求：Node.js LTS、`pnpm`（`12.x`）、Rust toolchain（见 `rust-toolchain.toml`）及对应平台的 **Tauri 2** 构建依赖。

```shell
# 1. 安装前端依赖
pnpm i

# 2. 拉取 chain-mihomo 内核、GeoData 与服务组件（支持按需设置 GITHUB_PROXY 镜像前缀）
pnpm run prebuild

# 3. 启动桌面开发环境（独立 .dev 应用数据目录隔离）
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

# Rust 工作区检查、Clippy 严格门禁与全量测试
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features clash-verge/clippy -- -D warnings
cargo test --workspace --features clash-verge/clippy

# 本地打包（Windows NSIS 可使用 -- --profile fast-release）
pnpm build:fast
```

---

## 致谢

- [clash-verge-rev/clash-verge-rev](https://github.com/clash-verge-rev/clash-verge-rev)：成熟稳健的 Tauri 2 + Mihomo 跨平台客户端底座。
- [zzzgydi/clash-verge](https://github.com/zzzgydi/clash-verge)：Clash Verge 初代 Tauri 客户端先驱。
- [MetaCubeX/mihomo](https://github.com/MetaCubeX/mihomo)：核心网络隧道与规则引擎。
- [tauri-apps/tauri](https://github.com/tauri-apps/tauri)：轻量安全的跨平台桌面应用框架。
- [vitejs/vite](https://github.com/vitejs/vite)：高性能现代前端构建工具链。

---

## 隐私与开源协议

- **隐私政策**：Clash Chain 不收集任何用户遥测数据，订阅、指纹、规则与探测记录均仅保留在本地设备。详情参见 [PRIVACY.md](./PRIVACY.md)。
- **开源协议**：本项目遵循 **GPL-3.0-only** 协议发布，详情参见 [LICENSE](./LICENSE)。
