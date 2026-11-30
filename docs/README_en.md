<h1 align="center">
  <img src="../src-tauri/icons/icon.png" alt="Clash Chain" width="128" />
  <br>
  Clash Chain
</h1>

<h3 align="center">
A fixed-exit chain-outbound proxy desktop client built with Tauri 2, Rust, and Mihomo.
</h3>

<p align="center">
  <a href="../README.md">简体中文</a> ·
  <a href="./README_en.md">English</a>
</p>

---

## Overview

**Clash Chain** builds upon the battle-tested Rust backend runtime of [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) while introducing an independent chain-outbound core crate (`crates/chain-outbound`) and a purpose-built React console tailored for **fixed exit IPs with resilient, automatically optimized upstream relay paths**.

In workflows requiring a strictly stable exit IP (e.g., residential or static exit endpoints), users need the terminal exit identity locked while transparently adapting upstream relay hops (`0-hop direct`, `1-hop relay`, or `2-hop tiered relay`) around transit congestion or entry disruptions. Clash Chain concentrates topology validation, multi-subscription fusion, three-layer routing compilation, fault attribution, throughput probing, and daily probe-budget governance inside Rust so runtime state remains singular and deterministic.

---

## Core Chain-Outbound Features (L0–L2)

- **Fixed-Exit Boundary & Fail-Closed Protection**
  - Compiles every fixed exit into an isolated managed selector (`_co.<exitId>.sel`) that never drifts across different exit endpoints.
  - Enforces strict `Fail-Closed` (`REJECT`) rules when a Layer 1 locked exit is missing or offline, preventing silent leaks over unintended paths.
  - Verifies exit IP before switching paths and immediately transitions to `Frozen` on baseline exit IP drift.
- **Read-Only Multi-Subscription Pool & Fingerprint Rebinding**
  - Keeps external subscriptions strictly read-only, matches nodes across subscription renames via credential/endpoint fingerprints, and namespaces internal objects under `_co.`.
- **Swimlane DAG Chain Workbench**
  - Interactive `@xyflow/react` canvas organized by Tier 1 relay / Tier 2 relay / Fixed Exit columns, with forward DAG validation supporting `0-hop`, `1-hop`, and `2-hop` paths plus candidate pruning.
- **Three-Layer Deterministic Routing & Mode 2A / Mode 2B**
  - **Layer 1**: High-priority business claims (domain / IP-CIDR / process → fixed exit or `REJECT`).
  - **Layer 2 (`Mode 2A` / `Mode 2B`)**: Built-in rule list (`Mode 2A`) or full primary-subscription compatibility (`Mode 2B`) preserving original `select` groups and `rule-providers`, injecting `exclude-filter: ^_co\.` into `include-all` groups, stripping upstream `dns:` and emitting clean managed `redir-host` DNS.
  - **Layer 3**: Configurable fallback target (`ChainExit` / `Direct` / primary group / `Reject`) with isolated `GLOBAL` mode semantics and top-banner bypass alerts.
- **L1 Two-Stage Manual Funnel Scan & Fault Attribution**
  - Runs on-demand two-stage diagnostics (`Stage 1` HTTP 204 RTT + `Detour` pruning with direct-failure bridge bypass; `Stage 2` Top-12 TTFB-stripped streaming throughput + exit IP verification) with live cancellation.
  - Resident Guard daemon separates `RelayEntry` vs `ExitUnreachable` faults across distinct entry domains and restores degraded manual primaries after cooldown + 3 consecutive healthy checks.
- **L2 Dynamic Active Set, Daily Budget Ledger & Ranker Engine**
  - Tracks active exits ($\mathcal{A} = \mathcal{A}_{\text{static}} \cup \mathcal{A}_{\text{layer2B}}$) across static targets and active Mode 2B selections; deselected exits enter zero-probe `Dormant` state.
  - Enforces UTC-resetting daily throughput probe caps (`50 MB/exit`, `80 MB/global`), falling back cleanly to Guard-only liveness (`DegradedGuard`) when exhausted.
  - Drives `4–5` path shortlist selection with exploration-slot pinning, `K = 2` hysteresis, `900s` cooldown, `1h -> 2h -> 4h` backoff, `Auto2Hop -> Auto1Hop` 85% failback, and a virtualized live connection audit table.

---

## Retained Runtime Foundation

Alongside the new chain-outbound engine, Clash Chain retains upstream runtime infrastructure:

- **Cross-Platform Tauri 2 + Rust 2024 Foundation**: Modular workspace architecture with Specta-generated TypeScript IPC contracts.
- **Embedded Mihomo (`Clash.Meta`) Cores**: Switchable `verge-mihomo` and `Alpha` binaries via Sidecar or privileged system service (`clash-verge-service`).
- **System Proxy, Guard & TUN Mode**: Managed OS proxy configuration, proxy guard, and virtual network adapter (`TUN`) support.
- **Modern UI & Themes**: Built with React 19, Tailwind CSS v4, and shadcn/Radix UI primitives with light/dark/system theme modes and system tray integration.

---

## Repository Layout

```text
clash-chain/
├── crates/
│   ├── chain-outbound/      # Core model, DAG, compiler, Guard, Ranker, and daily budget ledger
│   └── clash-verge-*/       # Retained runtime support crates (logging, limiter, draft, sysinfo, etc.)
├── src-tauri/               # Tauri 2 host, mihomo lifecycle, service IPC, and thin chain bridge
├── src/                     # React 19 + TS UI (Home, Workbench, Routing, Subscriptions, Audit, Settings)
├── scripts/                 # Sidecar prebuild fetcher, Specta contract generator, architecture checks
└── docs/                    # English documentation and assets
```

---

## Development & Verification

Prerequisites: Node.js LTS, `pnpm` (`12.x`), the Rust toolchain pinned in `rust-toolchain.toml`, and **Tauri 2** OS build dependencies.

```shell
# 1. Install frontend dependencies
pnpm i

# 2. Fetch Mihomo sidecars, GeoData, and service helpers (supports optional GITHUB_PROXY mirror)
pnpm run prebuild

# 3. Launch Tauri development app (uses isolated .dev app data directory)
pnpm dev
```

Full verification & packaging commands:

```shell
# Frontend contract, formatting, typecheck, lint, architecture boundary & unit tests
pnpm gen:contract --check
pnpm format:check
pnpm typecheck
pnpm lint
pnpm arch:check
pnpm knip:check
pnpm test

# Rust workspace checks, strict Clippy gate, and full test suite
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features clash-verge/clippy -- -D warnings
cargo test --workspace --features clash-verge/clippy

# Fast local release build (produces clash-chain / clash-chain.exe and platform installer)
pnpm build:fast
```

---

## Acknowledgements

Clash Chain builds on top of and draws inspiration from these open-source projects:

- [clash-verge-rev/clash-verge-rev](https://github.com/clash-verge-rev/clash-verge-rev): Reliable cross-platform Tauri 2 + Mihomo desktop runtime.
- [zzzgydi/clash-verge](https://github.com/zzzgydi/clash-verge): Original Tauri Clash Verge desktop client.
- [MetaCubeX/mihomo](https://github.com/MetaCubeX/mihomo): Core proxy tunnel and rule engine.
- [tauri-apps/tauri](https://github.com/tauri-apps/tauri): Fast, secure desktop runtime for web frontends.
- [vitejs/vite](https://github.com/vitejs/vite): Next-generation frontend build tooling.

---

## Privacy & License

- **Privacy**: Clash Chain collects zero telemetry; subscriptions, fingerprints, rules, and probe telemetry stay local on your device. See [PRIVACY.md](../PRIVACY.md).
- **License**: Released under **GPL-3.0-only**. See [LICENSE](../LICENSE).
