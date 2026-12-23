import { memo } from "react"
import { cn } from "cn"
import type { Mock } from "@/data/types"

export const mockAddress = (m: Mock) => `/mock/${m.id}/${m.token}/`

/** A mock is code of an agent. It runs in a sandbox, here as a small still picture. */
export const MockPreview = memo(function MockPreview({ mock, className }: { mock: Mock; className?: string }) {
  return (
    <div className={cn("relative aspect-video w-full overflow-hidden rounded-lg border bg-white", className)}>
      <iframe
        key={mock.version}
        src={`${mockAddress(mock)}?v=${mock.version}`}
        title={mock.title}
        sandbox="allow-scripts"
        loading="lazy"
        tabIndex={-1}
        aria-hidden="true"
        className="pointer-events-none absolute top-0 left-0 size-[400%] origin-top-left scale-25 border-0"
      />
    </div>
  )
})
