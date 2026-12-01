import type { DragEvent } from 'react'

import type { NodeRef, RelaySourceItem } from '@/api/chain'

export const WORKBENCH_DND_MIME = 'application/clash-chain-asset'

export type DropZone = 'relay1' | 'relay2' | 'exit'

export type WorkbenchDragPayload =
  | { kind: 'node'; node: NodeRef }
  | { kind: 'group'; sourceId: string; groupName: string }
  | { kind: 'subscription'; sourceId: string; label: string }

export function startAssetDrag(
  event: DragEvent<HTMLElement>,
  payload: WorkbenchDragPayload,
): void {
  const encoded = JSON.stringify(payload)
  event.dataTransfer.setData(WORKBENCH_DND_MIME, encoded)
  event.dataTransfer.setData('text/plain', encoded)
  event.dataTransfer.effectAllowed = 'copy'
}

export function parseDragPayload(raw: string): WorkbenchDragPayload | null {
  if (!raw) {
    return null
  }
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || !('kind' in parsed)) {
      return null
    }
    const candidate = parsed as WorkbenchDragPayload
    if (
      candidate.kind === 'node' ||
      candidate.kind === 'group' ||
      candidate.kind === 'subscription'
    ) {
      return candidate
    }
    return null
  } catch {
    return null
  }
}

export function payloadToRelayItem(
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
      }
    case 'subscription':
      return {
        kind: 'subscription',
        source_id: payload.sourceId,
        label: payload.label,
        exclude: [],
      }
  }
}

export function resolveZoneFromPointer(
  clientX: number,
  rect: DOMRect,
  hasExits: boolean,
  splitMode: boolean,
): DropZone {
  if (!hasExits) {
    return 'exit'
  }
  const ratio = (clientX - rect.left) / Math.max(rect.width, 1)
  if (splitMode) {
    if (ratio >= 0.68) {
      return 'exit'
    }
    return ratio >= 0.4 ? 'relay2' : 'relay1'
  }
  return ratio >= 0.62 ? 'exit' : 'relay1'
}
