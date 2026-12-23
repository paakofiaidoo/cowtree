import { ArrowLeftIcon } from "lucide-react"
import { RichText } from "@/components/rich-text"
import { Ago } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import type { Hit } from "@/data/types"
import { view } from "@/state/view"

export function Found({ hits }: { hits: Hit[] }) {
  return (
    <section aria-label="Search results" className="flex min-h-0 min-w-0 flex-1 flex-col bg-room">
      <header className="flex h-16 shrink-0 items-center gap-3 border-b bg-card px-3 md:px-6">
        <Button variant="ghost" size="icon-lg" className="-ml-1 md:hidden" aria-label="Back to the chats" onClick={() => view.set({ show: "list", hits: null, query: "" })}>
          <ArrowLeftIcon />
        </Button>
        <div>
          <h2 className="leading-tight font-bold">Found: {hits.length}</h2>
          <p className="text-xs text-muted-foreground">In messages, work, memory and old notes</p>
        </div>
      </header>
      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-3 scrollbar-thin md:p-6">
        {hits.map((h, i) => (
          <Card key={h.kind + h.head + i} size="sm" className="shrink-0" data-hit>
            <CardContent className="flex flex-col gap-1.5">
              <p className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                <Badge variant="secondary">{h.kind}</Badge>
                {h.head}
                {h.at ? <Ago at={h.at} /> : null}
              </p>
              <RichText text={h.text} className="text-sm" />
            </CardContent>
          </Card>
        ))}
        {!hits.length && <p className="text-muted-foreground">Nothing found. Try fewer words.</p>}
      </div>
    </section>
  )
}
