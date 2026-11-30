import {
  type BudgetStatusView,
  type ChainExitConfig_Serialize,
  type ChainSnapshotView_Serialize,
  type ClaimMatch,
  type ClaimTarget,
  type ClientRoutingConfig_Serialize,
  type CompileAlert_Serialize,
  type ConnectionAuditItem_Serialize,
  type DirectToExitPolicy,
  type ExitIpCheckResult_Serialize,
  type ExitRuntimeState,
  type ExitTelemetry_Serialize,
  type FailPolicy,
  type GlobalBypassWarning,
  type GroupCapsuleSummary,
  type Layer1Claim_Serialize,
  type Layer2Engine_Serialize,
  type ManualPathSpec,
  type ManualScanReport_Serialize,
  type NodeRef,
  type OutboundTarget,
  type PathScanEntry_Serialize,
  type PrimaryGroupView_Serialize,
  type ProbeSettings_Serialize,
  type RelaySourceItem_Serialize,
  type RelayTierMode,
  type RoutingMode,
  type ServicePackId,
  type SubscriptionSummary,
  commands,
} from '@/api/bindings'
import { invokeSafe } from '@/api/tauri'

export type ChainExit = ChainExitConfig_Serialize
export type ChainSnapshot = ChainSnapshotView_Serialize
export type RoutingConfig = ClientRoutingConfig_Serialize
export type CompileAlert = CompileAlert_Serialize
export type ConnectionAuditItem = ConnectionAuditItem_Serialize
export type ExitIpCheckResult = ExitIpCheckResult_Serialize
export type ExitTelemetry = ExitTelemetry_Serialize
export type Layer1Claim = Layer1Claim_Serialize
export type Layer2Engine = Layer2Engine_Serialize
export type ManualScanReport = ManualScanReport_Serialize
export type PathScanEntry = PathScanEntry_Serialize
export type PrimaryGroupView = PrimaryGroupView_Serialize
export type ProbeSettings = ProbeSettings_Serialize
export type RelaySourceItem = RelaySourceItem_Serialize

export type {
  BudgetStatusView,
  ClaimMatch,
  ClaimTarget,
  DirectToExitPolicy,
  ExitRuntimeState,
  FailPolicy,
  GlobalBypassWarning,
  GroupCapsuleSummary,
  ManualPathSpec,
  NodeRef,
  OutboundTarget,
  RelayTierMode,
  RoutingMode,
  ServicePackId,
  SubscriptionSummary,
}

export function fetchChainSnapshot(): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.getChainSnapshot())
}

export function saveRoutingConfig(
  routing: RoutingConfig,
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.saveRoutingConfig(routing))
}

export function switchDefaultOutbound(
  target: OutboundTarget,
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.switchDefaultOutbound(target))
}

export function switchRoutingMode(mode: RoutingMode): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.switchRoutingMode(mode))
}

export function upsertChainExit(exit: ChainExit): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.upsertChainExit(exit))
}

export function deleteChainExit(exitId: string): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.deleteChainExit(exitId))
}

export function toggleChainExitPause(
  exitId: string,
  paused: boolean,
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.toggleChainExitPause(exitId, paused))
}

export function verifyChainExitIp(exitId: string): Promise<ExitIpCheckResult> {
  return invokeSafe(() => commands.verifyChainExitIp(exitId))
}

export function saveProbeSettings(
  probe: ProbeSettings,
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.saveProbeSettings(probe))
}

export function fetchActiveConnectionsAudit(): Promise<ConnectionAuditItem[]> {
  return invokeSafe(() => commands.getActiveConnectionsAudit())
}

export function scanChainExit(exitId: string): Promise<ManualScanReport> {
  return invokeSafe(() => commands.scanChainExit(exitId))
}

export function cancelChainScan(exitId: string): Promise<null> {
  return invokeSafe(() => commands.cancelChainScan(exitId))
}

export function applyChainExitPath(
  exitId: string,
  pathObj: string,
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.applyChainExitPath(exitId, pathObj))
}

export function getPrimarySubscriptionGroups(): Promise<PrimaryGroupView[]> {
  return invokeSafe(() => commands.getPrimarySubscriptionGroups())
}

export function selectPrimaryGroupProxy(
  groupName: string,
  proxyName: string,
): Promise<null> {
  return invokeSafe(() =>
    commands.selectPrimaryGroupProxy(groupName, proxyName),
  )
}
