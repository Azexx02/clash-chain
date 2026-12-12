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
  <a href="./README_en.md">English</a> ·
  <a href="https://github.com/Azexx02/clash-chain/releases/">Releases</a>
</p>

---

## Downloads & Releases

- **Official Releases**: <https://github.com/Azexx02/clash-chain/releases/>
- Runs under its own isolated identity (`io.github.clash-chain.clash-chain`), config directory, privileged service (`clash-chain-service`), standalone core (`chain-mihomo`), and auto-launch task so it can coexist cleanly with Clash Verge Rev.

---

## Overview

**Clash Chain** builds upon the proven Rust runtime of [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) while introducing an independent `crates/chain-outbound` core engine and React workbench designed for **fixed exit IPs with resilient, automatically optimized upstream relay paths**.

In workflows requiring a strictly pinned exit IP (e.g., residential or static exit endpoints), users need the terminal exit identity locked while transparently adapting upstream relay hops (`0-hop direct`, `1-hop relay`, or `2-hop tiered relay`) around transit congestion or entry disruptions. Clash Chain handles multi-subscription fusion, DAG topology validation, deterministic routing compilation, 4-slot concurrent probing, multi-wave failover rescue, periodic RTT re-optimization, L3 history priors, and daily probe-budget governance directly in Rust.

---

## Core Features (v1.2)

- **Fixed-Exit Boundary & Fail-Closed Protection**
  - Compiles every fixed exit into an isolated managed selector (`_co.<exitId>.sel`) that never drifts across exit endpoints.
  - **Pinned Rules** support matching domains, IP-CIDR ranges, **live OS process picker / executable file browser**, and preset service packs → fixed exits, custom groups, subscription split groups, regular nodes, or `REJECT`, enforcing `Fail-Closed` leak protection by default.
  - Verifies exit IP before switching paths and transitions to `Frozen` on confirmed exit-side outage or baseline exit IP drift.
- **Read-Only Multi-Subscription Pool, Fingerprint Rebinding & Two-Tier Exclusion**
  - Keeps external subscriptions read-only while letting users exclude/restore unwanted nodes per subscription and create reusable custom proxy groups (`select` / `url-test` / `fallback` / `load-balance`).
  - Separates subscription-pool exclusions (hides across Home, pool drawer, and new custom groups) from workbench-pool exclusions (only affects newly dropped packages on the canvas).
  - Rebinds renamed nodes transparently via protocol + endpoint + credential fingerprints.
- **Topology Groups, Swimlane DAG Workbench & Live Telemetry**
  - Manage multiple **Topology Groups** with shared relay pools and upstream segments, supporting per-exit unified vs 2-tier split relay lanes.
  - 4-way smart handles with semantic route encoding: **Gold = Priority**, **Blue = Custom**, **Green = Auto Select** (animated dashed = currently active route, solid = standby manual route), plus live active-route RTT badges in the canvas toolbar and exit cards.
  - **Home Dashboard & OS Process Auditing**: Live IP info card, 1-minute real-time core memory & traffic chart, and a multi-stage connection ownership audit table backed by live OS process lookup.
- **Deterministic Routing Engine: Pinned Rules → Routine Rules → Default Outbound**
  - **Pinned Rules**: Highest priority with process picker support (`list_running_processes` / executable file picker) and `Fail-Closed` / `Fail-Open` control.
  - **Routine Rules**: Compiled in 4 deterministic phases (**Reject → Direct → Proxy Split → Domain-Only CN Fallback**):
    - **Base Rules**: Domain-only preset domestic direct rules (no `GEOIP,CN` false-direct), editable line-by-line with a dedicated **Quick Add** dialog targeting `DIRECT`, `REJECT`, fixed exits, custom groups, subscription groups, or regular nodes plus the Process Picker;
    - **Rule Sets**: Native Mihomo `rule-providers` with curated MetaCubeX `.mrs` catalog + custom URLs, scheduled updates, and manual refresh;
    - **Subscription Rules**: Safe opt-in extraction of direct, reject, and split-group rules from imported subscriptions (off by default) with a filterable preview dialog;
    - **Custom Direct / Reject** + clean managed `redir-host` DNS (stripping third-party `dns:` sections, preserving optional custom DNS YAML overrides).
  - **Home, Tray & Global Isolation**: Parity Home & Tray switcher for fixed exits, custom proxy groups, regular nodes, and direct; `mode: global` isolates Pinned Rules with a clear bypass alert banner.
- **4-Slot Parallel Probe Pool, Route-Selection Upgrades & Multi-Wave Failover Rescue**
  - **4-Slot Concurrent Probing & Fast Convergence**: Probes healthy exits and candidates in parallel across dedicated probe slots (deprioritizing `127.0.0.1` loopback placeholders), combining entry-domain clustering/bandit sampling, L3 prior ordering, early-stop convergence, and periodic 15-minute RTT re-optimization (`>= 20ms` & `>= 20%`).
  - **Multi-Wave Diverse Failover Rescue**: When a path becomes unreachable, sweeps across distinct entry domains and broader candidate waves to switch onto a healthy reachable route before freezing, reserving `Frozen` for verified exit-side failure or baseline exit IP drift.
  - **L1–L3 Intelligence**: Smart Stage 0 skipping, Stage 2 TTFB-stripped streaming throughput verification, UTC-resetting `50 MB/exit` + `80 MB/global` daily probe budget caps, `TimeSlot × envFingerprint` EWMA history priors with network-level timezone anchoring, and cross-entry exit bottleneck detection.

---

## Retained Runtime Foundation

- **Cross-Platform Tauri 2 + Rust 2024**: Modular Cargo workspace with Specta-generated TypeScript IPC bindings.
- **Decoupled Core & Privileged Service**: Launches standalone `chain-mihomo` / `chain-mihomo-alpha` binaries alongside vendored `clash-chain-service` with OS proxy guard and `TUN` adapter support.
- **Bilingual UI & Synced System Tray**: React 19 + Tailwind CSS v4 + shadcn/Radix UI with light/dark/system themes, EN/ZH language switching, and synced tray translations.

---

## Repository Layout

```text
clash-chain/
├── crates/
│   ├── chain-outbound/             # Core model, DAG, compiler, Guard, Ranker, L3 history & probers
│   ├── clash-verge-service-ipc/    # Vendored clash-chain-service IPC crate
│   └── clash-verge-*/              # Retained runtime crates (logging, limiter, draft, i18n, sysinfo, etc.)
├── src-tauri/                      # Tauri 2 host, standalone chain-mihomo launcher, tray & IPC bridge
├── src/                            # React 19 + TS UI (Home, Workbench, Routing, Subscriptions, Audit, Settings)
├── scripts/                        # Sidecar/core prebuild fetcher, Specta contract check, architecture check
└── docs/                           # English documentation and visual assets
```

---

## Development & Verification

Prerequisites: Node.js LTS, `pnpm` (`12.x`), the Rust toolchain pinned in `rust-toolchain.toml`, and **Tauri 2** OS build dependencies.

```shell
# 1. Install frontend dependencies
pnpm i

# 2. Fetch chain-mihomo cores, GeoData, and service helpers (supports optional GITHUB_PROXY)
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

# Fast local release build (Windows NSIS uses -- --profile fast-release)
pnpm build:fast
```

---

## Acknowledgements

- [clash-verge-rev/clash-verge-rev](https://github.com/clash-verge-rev/clash-verge-rev): Reliable cross-platform Tauri 2 + Mihomo desktop runtime.
- [zzzgydi/clash-verge](https://github.com/zzzgydi/clash-verge): Original Tauri Clash Verge desktop client.
- [MetaCubeX/mihomo](https://github.com/MetaCubeX/mihomo): Core proxy tunnel and rule engine.
- [tauri-apps/tauri](https://github.com/tauri-apps/tauri): Fast, secure desktop runtime for web frontends.
- [vitejs/vite](https://github.com/vitejs/vite): Next-generation frontend build tooling.

---

## Privacy & License

- **Privacy**: Clash Chain collects zero telemetry; subscriptions, fingerprints, rules, and probe logs remain local on your device. See [PRIVACY.md](../PRIVACY.md).
- **License**: Released under **GPL-3.0-only**. See [LICENSE](../LICENSE).
