import {
  type BudgetStatusView,
  type ChainExitConfig_Serialize,
  type ChainSnapshotView_Serialize,
  type ClaimMatch,
  type ClaimTarget,
  type ClientRoutingConfig_Serialize,
  type CompileAlert_Serialize,
  type ConnectionAuditItem_Serialize,
  type CustomProxyGroup_Serialize,
  type CustomProxyGroupType,
  type DirectToExitPolicy,
  type ExitIpCheckResult_Serialize,
  type ExitRuntimeState,
  type ExitTelemetry_Serialize,
  type FailPolicy,
  type GlobalBypassWarning,
  type GraphEndpoint_Serialize,
  type GroupCapsuleSummary,
  type Layer1Claim_Serialize,
  type Layer2Engine_Serialize,
  type ManualEdgePriority,
  type ManualGraphEdge_Serialize,
  type ManualScanReport_Serialize,
  type NodeRef,
  type OutboundTarget,
  type PathOrigin,
  type PathScanEntry_Serialize,
  type ProbeSettings_Serialize,
  type RelayPoolConfig_Serialize,
  type RelaySourceItem_Serialize,
  type RelayTierMode,
  type RoutineRuleTarget,
  type RoutingMode,
  type RuleSetBehavior,
  type RuleSetConfig_Serialize,
  type RuleSetFormat,
  type RuleSetRuntimeStatus,
  type RunningProcessItem,
  type ScanProgress,
  type ScanStage,
  type ServicePackId,
  type SubGroupRulePolicy_Serialize,
  type SubscriptionRulePolicy_Serialize,
  type SubscriptionRulesPreview_Serialize,
  type SubscriptionSummary_Serialize,
  type WorkbenchBoard_Serialize,
  commands,
} from '@/api/bindings'
import { invokeSafe } from '@/api/tauri'

export type ChainExit = ChainExitConfig_Serialize
export type ChainSnapshot = ChainSnapshotView_Serialize
export type RoutingConfig = ClientRoutingConfig_Serialize
export type CompileAlert = CompileAlert_Serialize
export type ConnectionAuditItem = ConnectionAuditItem_Serialize
export type CustomProxyGroup = CustomProxyGroup_Serialize
export type ExitIpCheckResult = ExitIpCheckResult_Serialize
export type ExitTelemetry = ExitTelemetry_Serialize
export type Layer1Claim = Layer1Claim_Serialize
export type Layer2Engine = Layer2Engine_Serialize
export type ManualGraphEdge = ManualGraphEdge_Serialize
export type ManualScanReport = ManualScanReport_Serialize
export type PathScanEntry = PathScanEntry_Serialize
export type ProbeSettings = ProbeSettings_Serialize
export type RelayPoolConfig = RelayPoolConfig_Serialize
export type RelaySourceItem = RelaySourceItem_Serialize
export type RuleSetConfig = RuleSetConfig_Serialize
export type SubGroupRulePolicy = SubGroupRulePolicy_Serialize
export type SubscriptionRulePolicy = SubscriptionRulePolicy_Serialize
export type SubscriptionRulesPreview = SubscriptionRulesPreview_Serialize
export type SubscriptionSummary = SubscriptionSummary_Serialize
export type WorkbenchBoard = WorkbenchBoard_Serialize

export type GraphEndpoint = GraphEndpoint_Serialize

export type {
  BudgetStatusView,
  ClaimMatch,
  ClaimTarget,
  CustomProxyGroupType,
  DirectToExitPolicy,
  ExitRuntimeState,
  FailPolicy,
  GlobalBypassWarning,
  GroupCapsuleSummary,
  ManualEdgePriority,
  NodeRef,
  OutboundTarget,
  PathOrigin,
  RelayTierMode,
  RoutineRuleTarget,
  RoutingMode,
  RuleSetBehavior,
  RuleSetFormat,
  RuleSetRuntimeStatus,
  RunningProcessItem,
  ScanProgress,
  ScanStage,
  ServicePackId,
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

export function setWorkbenchInspectedExit(
  exitId: string | null,
): Promise<null> {
  return invokeSafe(() => commands.setWorkbenchInspectedExit(exitId))
}

export function applyChainExitPath(
  exitId: string,
  pathObj: string,
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.applyChainExitPath(exitId, pathObj))
}

export function fetchNodeDelays(): Promise<Record<string, number>> {
  return invokeSafe(() => commands.getNodeDelays())
}

export function probeNodeDelays(
  nodes: NodeRef[],
): Promise<Record<string, number | null>> {
  return invokeSafe(() => commands.probeNodeDelays(nodes))
}

export function setExcludedRelayNodes(
  excluded: string[],
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.setExcludedRelayNodes(excluded))
}

export function setSubscriptionExcludedNodes(
  excluded: string[],
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.setSubscriptionExcludedNodes(excluded))
}

export function saveWorkbenchBoards(
  boards: WorkbenchBoard[],
  exits: ChainExit[],
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.saveWorkbenchBoards(boards, exits))
}

export function saveCustomProxyGroups(
  groups: CustomProxyGroup[],
): Promise<ChainSnapshot> {
  return invokeSafe(() => commands.saveCustomProxyGroups(groups))
}

export function previewSubscriptionExtractedRules(
  sourceId: string,
  limit?: number,
): Promise<SubscriptionRulesPreview> {
  return invokeSafe(() =>
    commands.previewSubscriptionExtractedRules(sourceId, limit ?? null),
  )
}

export function getRuleSetStatuses(): Promise<
  Record<string, RuleSetRuntimeStatus>
> {
  return invokeSafe(() => commands.getRuleSetStatuses())
}

export function refreshRuleSet(
  rulesetId: string,
): Promise<RuleSetRuntimeStatus | null> {
  return invokeSafe(() => commands.refreshRuleSet(rulesetId))
}

export function listRunningProcesses(): Promise<RunningProcessItem[]> {
  return invokeSafe(() => commands.listRunningProcesses())
}

export function pickProcessExecutable(): Promise<string | null> {
  return invokeSafe(() => commands.pickProcessExecutable())
}
