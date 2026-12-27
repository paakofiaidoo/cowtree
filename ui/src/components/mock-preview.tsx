import { memo, useEffect, useRef, useState } from "react"
import { cn } from "cn"
import { openMock } from "@/state/view"
import type { Mock } from "@/data/types"

export const mockAddress = (m: Mock) => `/mock/${m.id}/${m.token}/`

/** The mock is drawn on a screen of this size and made small, so every card shows the same computer view. */
const SCREEN = { width: 1280, height: 720 }

/** A mock is code of an agent. It runs in a sandbox, here as a small still picture. It loads only when it comes near the screen. */
export const MockPreview = memo(function MockPreview({ mock, className }: { mock: Mock; className?: string }) {
  const box = useRef<HTMLDivElement>(null)
  const [scale, setScale] = useState(0)
  const [near, setNear] = useState(false)
  useEffect(() => {
    const el = box.current
    if (!el) return
    const size = new ResizeObserver(() => setScale(el.clientWidth / SCREEN.width))
    size.observe(el)
    const seen = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && setNear(true), { rootMargin: "600px" })
    seen.observe(el)
    return () => {
      size.disconnect()
      seen.disconnect()
    }
  }, [])
  return (
    <div ref={box} data-preview={mock.id} className={cn("relative aspect-video w-full overflow-hidden rounded-lg border bg-white", className)}>
      {mock.gone ? (
        <p className="absolute inset-0 grid place-items-center p-3 text-center text-sm text-neutral-600">The file of this mock is gone. Ask the agent to show it again.</p>
      ) : (
        near &&
        scale > 0 && (
          <iframe
            key={mock.version}
            src={`${mockAddress(mock)}?v=${mock.version}`}
            title={mock.title}
            sandbox="allow-scripts"
            tabIndex={-1}
            aria-hidden="true"
            width={SCREEN.width}
            height={SCREEN.height}
            style={{ scale: String(scale) }}
            className="pointer-events-none absolute top-0 left-0 max-w-none origin-top-left border-0"
          />
        )
      )}
      {!mock.gone && (
        <button type="button" onClick={() => openMock(mock.id)} aria-label={`Open ${mock.title} big`} className="absolute inset-0 cursor-zoom-in outline-none focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:ring-inset" />
      )}
    </div>
  )
})
