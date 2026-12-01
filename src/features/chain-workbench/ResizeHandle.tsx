import { type PointerEvent, useRef } from 'react'

interface ResizeHandleProps {
  ariaLabel: string
  onDelta: (dx: number) => void
}

export function ResizeHandle({ ariaLabel, onDelta }: ResizeHandleProps) {
  const lastXRef = useRef<number | null>(null)

  const handlePointerDown = (event: PointerEvent<HTMLDivElement>) => {
    event.preventDefault()
    lastXRef.current = event.clientX
    event.currentTarget.setPointerCapture(event.pointerId)
  }

  const handlePointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (lastXRef.current === null) {
      return
    }
    const dx = event.clientX - lastXRef.current
    lastXRef.current = event.clientX
    if (dx !== 0) {
      onDelta(dx)
    }
  }

  const handlePointerUp = (event: PointerEvent<HTMLDivElement>) => {
    if (lastXRef.current !== null) {
      lastXRef.current = null
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId)
      }
    }
  }

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={ariaLabel}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      className="group relative flex w-1.5 shrink-0 cursor-col-resize items-center justify-center bg-border/40 transition-colors hover:bg-primary/40"
    >
      <div className="h-8 w-0.5 rounded-full bg-muted-foreground/40 group-hover:bg-primary" />
    </div>
  )
}
