import { Handle, Position, useConnection } from '@xyflow/react'
import { useState } from 'react'

interface NodeFourWayHandlesProps {
  nodeId: string
  absX: number
  absY: number
  width: number
  height: number
  showLeft?: boolean
  showRight?: boolean
  allowIncoming?: boolean
  allowOutgoing?: boolean
  connectedHandles?: ReadonlySet<string>
}

interface PackageChildHandlesProps {
  nodeId: string
  packageKey: string
  absX: number
  absY: number
  height: number
  connectedHandles?: ReadonlySet<string>
}

function dist(ax: number, ay: number, bx: number, by: number): number {
  return Math.hypot(ax - bx, ay - by)
}

const HANDLE_BASE =
  '!z-20 !h-2.5 !w-2.5 !border-2 !border-background transition-opacity duration-150'

export function NodeFourWayHandles({
  nodeId,
  absX,
  absY,
  width,
  height,
  showLeft = true,
  showRight = true,
  allowIncoming = true,
  allowOutgoing = true,
  connectedHandles,
}: NodeFourWayHandlesProps) {
  const [hoverZone, setHoverZone] = useState<'top' | 'bottom' | null>(null)
  const conn = useConnection()

  const draggingOther = Boolean(
    conn.inProgress && conn.to && conn.fromNode?.id !== nodeId,
  )
  const px = conn.to?.x ?? 0
  const py = conn.to?.y ?? 0

  const dLeft = showLeft ? dist(px, py, absX, absY + height / 2) : Infinity
  const dRight = showRight
    ? dist(px, py, absX + width, absY + height / 2)
    : Infinity
  const dTop = dist(px, py, absX + width / 2, absY)
  const dBottom = dist(px, py, absX + width / 2, absY + height)

  const nearestLR = Math.min(dLeft, dRight)
  const topProx =
    draggingOther && allowIncoming && dTop <= 46 && dTop + 4 < nearestLR
  const bottomProx =
    draggingOther && allowIncoming && dBottom <= 46 && dBottom + 4 < nearestLR

  const showTop =
    topProx ||
    (!conn.inProgress &&
      ((allowOutgoing && hoverZone === 'top') ||
        Boolean(connectedHandles?.has('top'))))
  const showBottom =
    bottomProx ||
    (!conn.inProgress &&
      ((allowOutgoing && hoverZone === 'bottom') ||
        Boolean(connectedHandles?.has('bottom'))))

  return (
    <>
      {showLeft ? (
        <Handle
          id="left"
          type="target"
          position={Position.Left}
          isConnectableStart={false}
          isConnectableEnd={allowIncoming}
          className={`${HANDLE_BASE} !bg-primary ${
            draggingOther && dLeft <= 56 ? '!h-3 !w-3' : ''
          }`}
        />
      ) : null}

      {showRight ? (
        <Handle
          id="right"
          type="source"
          position={Position.Right}
          isConnectableStart={allowOutgoing}
          isConnectableEnd={false}
          className={`${HANDLE_BASE} !bg-primary ${
            draggingOther ? 'opacity-25' : ''
          }`}
        />
      ) : null}

      <div
        className="nodrag absolute -top-2.5 left-1/4 z-10 h-4 w-1/2"
        onMouseEnter={() => setHoverZone('top')}
        onMouseLeave={() => setHoverZone(null)}
      />
      <Handle
        id="top"
        type={allowOutgoing ? 'source' : 'target'}
        position={Position.Top}
        isConnectableStart={allowOutgoing}
        isConnectableEnd={allowIncoming}
        onMouseEnter={() => setHoverZone('top')}
        onMouseLeave={() => setHoverZone(null)}
        className={`${HANDLE_BASE} !bg-primary ${
          showTop ? 'opacity-100' : 'opacity-0'
        }`}
      />

      <div
        className="nodrag absolute -bottom-2.5 left-1/4 z-10 h-4 w-1/2"
        onMouseEnter={() => setHoverZone('bottom')}
        onMouseLeave={() => setHoverZone(null)}
      />
      <Handle
        id="bottom"
        type={allowOutgoing ? 'source' : 'target'}
        position={Position.Bottom}
        isConnectableStart={allowOutgoing}
        isConnectableEnd={allowIncoming}
        onMouseEnter={() => setHoverZone('bottom')}
        onMouseLeave={() => setHoverZone(null)}
        className={`${HANDLE_BASE} !bg-primary ${
          showBottom ? 'opacity-100' : 'opacity-0'
        }`}
      />
    </>
  )
}

export function PackageChildHandles({
  nodeId,
  packageKey,
  absX,
  absY,
  height,
  connectedHandles,
}: PackageChildHandlesProps) {
  const [hoverRight, setHoverRight] = useState(false)
  const conn = useConnection()

  const fromData = conn.fromNode?.data as { packageKey?: unknown } | undefined
  const samePackage =
    typeof fromData?.packageKey === 'string' &&
    fromData.packageKey === packageKey

  const draggingOther = Boolean(
    conn.inProgress && conn.to && conn.fromNode?.id !== nodeId && !samePackage,
  )
  const px = conn.to?.x ?? 0
  const py = conn.to?.y ?? 0

  const dLeft = dist(px, py, absX, absY + height / 2)
  const showLeft =
    (draggingOther && dLeft <= 52) ||
    (!conn.inProgress && Boolean(connectedHandles?.has('left')))
  const showRight =
    !conn.inProgress && (hoverRight || Boolean(connectedHandles?.has('right')))

  return (
    <>
      <Handle
        id="left"
        type="target"
        position={Position.Left}
        isConnectableStart={false}
        isConnectableEnd={!samePackage}
        className={`${HANDLE_BASE} !bg-primary ${
          showLeft ? 'opacity-100' : 'opacity-0'
        }`}
      />

      <div
        className="nodrag absolute -right-2.5 top-1/4 z-10 h-1/2 w-4"
        onMouseEnter={() => setHoverRight(true)}
        onMouseLeave={() => setHoverRight(false)}
      />
      <Handle
        id="right"
        type="source"
        position={Position.Right}
        isConnectableStart={true}
        isConnectableEnd={false}
        onMouseEnter={() => setHoverRight(true)}
        onMouseLeave={() => setHoverRight(false)}
        className={`${HANDLE_BASE} !bg-primary ${
          showRight ? 'opacity-100' : 'opacity-0'
        }`}
      />
    </>
  )
}
