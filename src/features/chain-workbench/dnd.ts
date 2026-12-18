import type { DragEvent } from 'react'

import type {
  ChainExit,
  NodeRef,
  RelayPoolConfig,
  RelaySourceItem,
} from '@/api/chain'
import {
  SWIMLANE_COL_PAD,
  SWIMLANE_COL_WIDTH,
  SWIMLANE_COL_X,
  SWIMLANE_EXIT_WIDTH,
} from '@/features/chain-workbench/layout'
import { collectSwimlaneRelayItems } from '@/features/chain-workbench/swimlaneItems'
import { type MessageMap, getT } from '@/locales/messages'

export const WORKBENCH_DND_MIME = 'application/clash-chain-asset'

export type DropZone = 'relay1' | 'relay2' | 'exit'

export type WorkbenchDragPayload =
  | { kind: 'node'; node: NodeRef }
  | { kind: 'group'; sourceId: string; groupName: string }
  | { kind: 'subscription'; sourceId: string; label: string }
  | {
      kind: 'customGroup'
      groupId: string
      label: string
      hasPhysicalMembers: boolean
    }

interface SwimlaneColumnBound {
  key: DropZone
  title: string
  x: number
  y: number
  width: number
  height: number
}

export function computeSwimlaneBounds(
  boardExits: ChainExit[],
  relayPool: RelayPoolConfig,
  minHeight = 180,
  t: MessageMap = getT(),
): SwimlaneColumnBound[] {
  const tierMode = relayPool.tierMode
  const { tier1, tier2 } = collectSwimlaneRelayItems(relayPool)
  const maxRowsHeight = Math.max(
    minHeight,
    tier1.length * 88 + 36,
    tierMode === 'split2_tier' ? tier2.length * 88 + 36 : 0,
    boardExits.length * 118 + 36,
  )
  const y = 8
  const cols: SwimlaneColumnBound[] = [
    {
      key: 'relay1',
      title: tierMode === 'split2_tier' ? t.zoneRelay1 : t.zoneRelayPool,
      x: SWIMLANE_COL_X.tier1 - SWIMLANE_COL_PAD,
      y,
      width: SWIMLANE_COL_WIDTH + SWIMLANE_COL_PAD * 2,
      height: maxRowsHeight,
    },
  ]
  if (tierMode === 'split2_tier') {
    cols.push({
      key: 'relay2',
      title: t.zoneRelay2,
      x: SWIMLANE_COL_X.tier2 - SWIMLANE_COL_PAD,
      y,
      width: SWIMLANE_COL_WIDTH + SWIMLANE_COL_PAD * 2,
      height: maxRowsHeight,
    })
  }
  const exitX =
    tierMode === 'split2_tier'
      ? SWIMLANE_COL_X.exitSplit
      : SWIMLANE_COL_X.exitUnified
  cols.push({
    key: 'exit',
    title: t.zoneExit,
    x: exitX - SWIMLANE_COL_PAD,
    y,
    width: SWIMLANE_EXIT_WIDTH + SWIMLANE_COL_PAD * 2,
    height: maxRowsHeight,
  })
  return cols
}

export function startAssetDrag(
  event: DragEvent<HTMLElement>,
  payload: WorkbenchDragPayload,
): void {
  const encoded = JSON.stringify(payload)
  event.dataTransfer.setData(WORKBENCH_DND_MIME, encoded)
  event.dataTransfer.setData('text/plain', encoded)
  event.dataTransfer.effectAllowed = 'copy'
}

function parseDragPayload(raw: string): WorkbenchDragPayload | null {
  if (!raw) return null
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || !('kind' in parsed)) {
      return null
    }
    const candidate = parsed as WorkbenchDragPayload
    if (
      candidate.kind === 'node' ||
      candidate.kind === 'group' ||
      candidate.kind === 'subscription' ||
      candidate.kind === 'customGroup'
    ) {
      return candidate
    }
    return null
  } catch {
    return null
  }
}

function payloadToRelayItem(
  payload: WorkbenchDragPayload,
): RelaySourceItem | null {
  switch (payload.kind) {
    case 'node':
      return { kind: 'node', node: payload.node }
    case 'group':
      return {
        kind: 'group',
        source_id: payload.sourceId,
        group_name: payload.groupName,
        exclude: [],
        instance_id: null,
      }
    case 'subscription':
      return {
        kind: 'subscription',
        source_id: payload.sourceId,
        label: payload.label,
        exclude: [],
        instance_id: null,
      }
    case 'customGroup':
      return {
        kind: 'customGroup',
        group_id: payload.groupId,
        label: payload.label,
        exclude: [],
        instance_id: null,
      }
  }
}

export function resolveZoneFromFlowX(
  flowX: number,
  splitMode: boolean,
): DropZone {
  if (splitMode) {
    const t1ToT2 = (SWIMLANE_COL_X.tier1 + 240 + SWIMLANE_COL_X.tier2) / 2
    const t2ToExit = (SWIMLANE_COL_X.tier2 + 240 + SWIMLANE_COL_X.exitSplit) / 2
    if (flowX >= t2ToExit) return 'exit'
    return flowX >= t1ToT2 ? 'relay2' : 'relay1'
  }
  const t1ToExit = (SWIMLANE_COL_X.tier1 + 240 + SWIMLANE_COL_X.exitUnified) / 2
  return flowX >= t1ToExit ? 'exit' : 'relay1'
}

export type CanvasDropOutcome =
  | { kind: 'ignore' }
  | { kind: 'notice'; message: string }
  | { kind: 'createExit'; node: NodeRef }
  | { kind: 'addRelay'; tier: 1 | 2; item: RelaySourceItem }

export function evaluateCanvasDrop(
  rawData: string,
  flowX: number,
  splitMode: boolean,
): CanvasDropOutcome {
  const t = getT()
  const payload = parseDragPayload(rawData)
  if (!payload) return { kind: 'ignore' }
  const zone = resolveZoneFromFlowX(flowX, splitMode)
  if (zone === 'exit') {
    if (payload.kind !== 'node') {
      return {
        kind: 'notice',
        message: t.dropOnlyPhysicalExitNotice,
      }
    }
    return { kind: 'createExit', node: payload.node }
  }
  if (payload.kind === 'customGroup' && !payload.hasPhysicalMembers) {
    return {
      kind: 'notice',
      message: t.dropCustomGroupEmptyNotice,
    }
  }
  const item = payloadToRelayItem(payload)
  if (!item) return { kind: 'ignore' }
  const tier: 1 | 2 = zone === 'relay2' && splitMode ? 2 : 1
  return { kind: 'addRelay', tier, item }
}
