import { memo, useEffect, useRef, useState } from "react"
import { cn } from "cn"
import { FlameIcon, GitPullRequestIcon, MessageSquareIcon, UndoIcon } from "lucide-react"
import { Face } from "@/components/face"
import { ProductTag } from "@/components/product-tag"
import { Ago } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Progress } from "@/components/ui/progress"
import { useHub } from "@/data/hub"
import { nameOf } from "@/data/agents"
import type { Task } from "@/data/types"
import { cut, keyOf, linkName, linkOf, restOf, titleOf } from "@/lib/text"
import { view } from "@/state/view"
import { dragCard, type Edge } from "./drag"
import { flash } from "./flash"

export const TaskCard = memo(function TaskCard({ task: t }: { task: Task }) {
  const box = useRef<HTMLDivElement>(null)
  const [lifted, setLifted] = useState(false)
  const [edge, setEdge] = useState<Edge>(null)
  const landed = flash.use((f) => f.task === t.id)
  const agent = useHub((s) => nameOf(s, t.agent))
  useEffect(() => dragCard(box.current!, t.id, setLifted, setEdge), [t.id])

  const open = () => view.set({ task: t.id })
  const rest = restOf(t)
  const link = linkOf(t)
  const percent = Number(t.percent) || 0
  return (
    <div
      ref={box}
      role="button"
      tabIndex={0}
      data-task={t.id}
      onClick={open}
      onKeyDown={(e) => {
        if (e.key !== "Enter" && e.key !== " ") return
        e.preventDefault()
        open()
      }}
      className={cn(
        "relative flex shrink-0 cursor-grab! flex-col gap-2.5 rounded-lg border bg-card px-3.5 py-3 text-left outline-none hover:border-input focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50",
        lifted && "opacity-40",
        landed && "landed",
      )}
    >
      {edge && <DropLine edge={edge} />}
      <div className="flex flex-col gap-1 wrap-anywhere">
        <h3 className="text-sm leading-snug font-semibold">{titleOf(t)}</h3>
        {rest && <p className="line-clamp-2 text-xs text-muted-foreground">{cut(rest, 140)}</p>}
      </div>
      {(t.product || t.giver === "user" || t.urgent || link || t.status === "back") && (
        <div className="flex flex-wrap gap-1.5">
          {t.product && <ProductTag name={t.product} />}
          {t.giver === "user" && <Badge variant="outline">Your order</Badge>}
          {!!t.urgent && (
            <Badge variant="destructive">
              <FlameIcon />
              Urgent
            </Badge>
          )}
          {t.status === "back" && (
            <Badge variant="destructive">
              <UndoIcon />
              Sent back
            </Badge>
          )}
          {link && (
            <Badge variant="secondary" className="max-w-full">
              <GitPullRequestIcon />
              <span className="truncate">{linkName(link)}</span>
            </Badge>
          )}
        </div>
      )}
      {percent > 0 && (
        <div className="flex items-center gap-2 text-xs text-muted-foreground">
          <Progress value={percent} aria-label={`${percent}% done`} className="flex-1" />
          {percent}%
        </div>
      )}
      <div className="flex items-center gap-2.5 text-xs text-muted-foreground">
        <span className="font-semibold whitespace-nowrap">{keyOf(t)}</span>
        <span className="ml-auto flex items-center gap-1" aria-label={`${t.log.length} notes`}>
          <MessageSquareIcon className="size-3.5" />
          {t.log.length}
        </span>
        <Ago at={(t.log.at(-1) ?? t).at} className="truncate" />
        <span title={agent}>
          <Face name={t.agent} size="sm" />
          <span className="sr-only">{agent}</span>
        </span>
      </div>
    </div>
  )
})

function DropLine({ edge }: { edge: "top" | "bottom" }) {
  return (
    <span
      className={cn(
        "pointer-events-none absolute inset-x-0 z-10 h-0.5 bg-fresh before:absolute before:-top-[3px] before:-left-0.5 before:size-2 before:rounded-full before:border-2 before:border-fresh before:bg-card",
        edge === "top" ? "-top-1.5" : "-bottom-1.5",
      )}
    />
  )
}
