# src/AGENTS.md — 前端 UI 与拓扑画布规范

本文件约束 `src/` 下全部前端代码。执行本文件前须先遵守根目录 `AGENTS.md` 中的全局铁律。

---

## 1. 前端技术栈锁定（严禁擅自扩充）

- **框架与语言**：React + TypeScript（`strict: true`、`noUncheckedIndexedAccess: true`）。
- **样式与组件**：**Tailwind CSS + shadcn/ui（Radix UI 版） + `lucide-react`**。
- **拓扑画布**：**`@xyflow/react` (v12)**。
- **状态管理**：**Zustand**（分片 Store）。
- **大数据表格/日志**：**`@tanstack/react-table` + `@tanstack/react-virtual`**（仅用于实时连接审计表、内核日志等高频长列表）。

**明确禁止**：
- **禁止混入第二套 UI 框架**（严禁引入 MUI、Ant Design、Chakra 或自定义全局 CSS 框架）。
- **禁止引入重型图布局引擎**（如 `elkjs`、`dagre`）或未经批准的动画库/表单库。
- 未经用户明确同意，**禁止擅自 `pnpm add` 新依赖**。

---

## 2. 设计风格与 shadcn/ui 使用纪律

1. **桌面工具美学，拒绝视觉噪音**
   - 面向现代桌面客户端（克制、高信息密度、清晰层级，参考 Linear / Raycast 质感）。
   - **禁止堆砌装饰性元素**：不要添加无意义的渐变发光背景、大面积留白营销卡片或花哨入场动画；状态变化优先使用清晰的徽章、颜色语义和微过渡。
2. **语义化 Token 铁律（确保明暗主题无损切换）**
   - 颜色、边框、表面层级严格使用 shadcn/Tailwind 语义化变量（`bg-background`、`bg-card`、`text-foreground`、`text-muted-foreground`、`border-border`、`text-destructive` 等）。
   - **严禁在组件中硬编码十六进制色值或 RGB**（如 `#1e1e2e`、`bg-[#fff]`）。
   - 保持项目内 Tailwind 版本语法统一（以 `package.json` 实际安装的 v3 或 v4 为准，严禁混写两代语法）。
3. **保护基础原语只读**
   - `src/components/ui/` 下由 shadcn CLI 生成的基础组件保持干净原样，**禁止往里塞入任何业务状态、IPC 调用或代理领域文案**。
   - 业务定制通过外层组合组件与 `cn()` 传入类名完成。

---

## 3. 类型、状态管理与跨端 IPC 边界

1. **统一 IPC 封装层**
   - 所有 Tauri `invoke` 与事件监听统一收口在 `src/api/tauri.ts`（或按域拆分的 `src/api/*.ts`）中并导出强类型函数。
   - **严禁在 React 组件或 Store 中直接散落调用裸 `invoke()`**。
2. **高频遥测状态隔离（防整页卡顿）**
   - 延迟、吞吐、熔断倒计时、连接数等高频变化数据必须放入独立 Zustand Store，组件通过**细粒度 selector** 订阅单个节点/字段，禁止把高频状态塞进 React Context 触发整树重渲染。
3. **TypeScript 严格约束**
   - **严禁使用 `any`**；外部不可信边界用 `unknown` 收窄，或直接复用与 Rust 严格对齐的生成/定义类型。
   - 优先用 **Discriminated Unions（可辨识联合类型）** 表达 UI 状态（如 `{ status: "idle" } | { status: "scanning"; progress: number } | { status: "error"; reason: string }`），禁止堆砌互相冲突的布尔 flag（`isLoading && isPaused && isError`）。
   - **禁止冗余防御**：类型已保证非空的字段禁止习惯性加 `?.` 和 `?? "-"` 掩盖数据契约错误。

---

## 4. `@xyflow/react` 链式拓扑画布铁律

链式工作台呈现为**固定列泳道卡片板**，底层由 `@xyflow/react` 接管连线、端口交互与事件命中，**严禁手搓 SVG 贝塞尔曲线坐标或 DOM `getBoundingClientRect` 连线计算**。

1. **固定泳道确定性布局（不做无限自由白板）**
   - 画布严格分为 2 列（默认：`中继区 | 出口区`）或 3 列（高级：`1 级中继区 | 2 级中继区 | 出口区`）。
   - 节点位置由纯函数按列号定 `x`、按组内序号定 `y` 确定性算出；状态/吞吐更新时**绝不触发重新布局**。
   - 左侧跨配置节点抽屉向泳道拖入节点或订阅胶囊时，使用原生 HTML5 DnD 落入对应泳道列并派发命令给 Rust 持久化。
2. **自定义 Node / Edge 保持纯展示**
   - 画布内的中继卡片、集合胶囊卡片、出口卡片直接复用 shadcn `<Card>` / `<Badge>`，且必须用 `React.memo` 包裹。
   - 节点内部仅通过 Zustand 订阅**自身 `nodeId` 对应的遥测切片**，严禁在 Node 组件内发起 IPC、写 `setInterval` 或遍历全量节点列表。
3. **清晰控制连线密度与交互语义**
   - **自动模式（未手动连线）**：不绘制几十条杂乱全连接线，仅展示一条从当前 Champion 中继（或自动池）指向活跃出口的动态流动边，边标签显示实时吞吐/延迟。
   - **手动 DAG 连线**：通过 `isValidConnection` 做交互级即时拦截（仅允许前级向右连向后级，禁止同列回环，最终合法性仍由 Rust 校验）；**实线 = 主路径（每出口唯一）**，**虚线 = 备选路径（带 `B1 / B2` 序号标签）**，支持点击边切换主/备或删除。

---

## 5. 推荐目录结构骨架

保持按业务域垂直划分，避免文件堆成一锅粥：

~~~text
src/
├── AGENTS.md                   # 本规范文件
├── api/                        # 唯一 Tauri IPC 与事件订阅封装层
│   ├── tauri.ts                # 基础调用封装与错误归一化
│   ├── chain.ts                # 链式出站、拓扑、探测与历史命令
│   └── routing.ts              # 三层路由、订阅源、连接审计命令
├── components/
│   ├── ui/                     # shadcn/ui 原始组件（禁止塞业务逻辑）
│   └── layout/                 # 应用外壳（侧边栏、全局模式警示条）
├── stores/                     # Zustand 分片 Store（拓扑、遥测、路由）
├── features/
│   ├── home/                   # 首页：默认出口单选、规则/全局切换、IP 状态卡
│   ├── chain-workbench/        # 链式工作台：节点抽屉、@xyflow/react 泳道画布、扫描面板
│   │   ├── components/         # 自定义 Node / Edge / 泳道容器
│   │   ├── layout.ts           # 纯函数：确定性列泳道坐标计算
│   │   └── index.tsx
│   ├── routing/                # 第 1 层业务强锁、第 2 层模式 2A/2B 切换与策略组折叠页
│   ├── audit/                  # 实时连接归属审计（一键加第 1 层强锁）、内核日志
│   ├── subscriptions/          # 多订阅/本地配置资产池管理
│   └── settings/               # 探测预算、托管 DNS、TUN/系统代理等基础设置
└── lib/
    └── utils.ts                # 通用纯工具（如 cn()）
~~~

---

## 6. 前端改动自检清单

提交前快速核对：
- [ ] `pnpm typecheck` 与 `pnpm lint` 全绿，无新增 `any` 或空 `catch`。
- [ ] 明暗主题下均无硬编码色值破版，无全局警示条遮挡问题。
- [ ] 模拟高频吞吐刷新时，画布非相关节点不发生多余重渲染。
- [ ] 所有拓扑/路由变更均已持久化至 Rust，前端未私藏第二份真相源。