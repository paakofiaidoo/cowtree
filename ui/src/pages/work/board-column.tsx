import { useEffect, useRef, useState } from "react"
import { cn } from "cn"
import { PlusIcon } from "lucide-react"
import { StageIcon } from "@/components/stage-icon"
import { Button } from "@/components/ui/button"
import { canAdd, type Column } from "@/data/board"
import { view } from "@/state/view"
import { AddCard } from "./add-card"
import { dropColumn } from "./drag"
import { TaskCard } from "./task-card"
import { WaitCard } from "./wait-card"

export function BoardColumn({ column: { id, name, waits, tasks } }: { column: Column }) {
  const adding = view.use((v) => v.adding === id)
  const [over, setOver] = useState(false)
  const box = useRef<HTMLElement>(null)
  const cards = useRef<HTMLDivElement>(null)
  useEffect(() => dropColumn(box.current!, cards.current!, id, setOver), [id])
  return (
    <section
      ref={box}
      data-col={id}
      aria-label={name}
      className={cn("flex min-h-0 w-[84vw] max-w-80 shrink-0 snap-center flex-col rounded-xl bg-column transition-colors md:w-68", over && "bg-column-over")}
    >
      <header className="flex h-12 shrink-0 items-center gap-2 pr-2 pl-3.5">
        <StageIcon stage={id} />
        <h2 className="truncate text-sm font-bold">{name}</h2>
        <span className="text-sm text-muted-foreground">{waits.length + tasks.length}</span>
        {canAdd(id) && (
          <Button variant="ghost" size="icon-sm" className="ml-auto text-muted-foreground" aria-label={`Add work to ${name}`} onClick={() => view.set({ adding: id })}>
            <PlusIcon />
          </Button>
        )}
      </header>
      <div ref={cards} data-cards className="flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto px-2 pt-0.5 pb-3 scrollbar-thin">
        {adding && <AddCard stage={id} />}
        {waits.map((n) => (
          <WaitCard key={n.key} need={n} />
        ))}
        {tasks.map((t) => (
          <TaskCard key={t.id} task={t} />
        ))}
      </div>
    </section>
  )
}
