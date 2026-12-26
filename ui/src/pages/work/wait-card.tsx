import { Button } from "@/components/ui/button"
import { AgentName, Face } from "@/components/face"
import { Ago } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import type { Need } from "@/data/agents"
import { cut } from "@/lib/text"
import { openChat, openMock } from "@/state/view"

/** A question, a yes or a mock of an agent. It is answered, not dragged. */
export function WaitCard({ need: n }: { need: Need }) {
  return (
    <Button variant="ghost" size="row"
      onClick={() => (n.kind === "mock" ? openMock(n.id) : openChat(n.agent, "you"))}
      className="flex w-full items-stretch shrink-0 flex-col gap-2.5 rounded-lg border border-wait-line bg-wait-soft hover:bg-wait-soft px-3.5 py-3 text-left outline-none hover:border-wait focus-visible:ring-3 focus-visible:ring-ring/50"
    >
      <Badge variant="wait">{n.label}</Badge>
      <span className="text-sm leading-snug font-semibold wrap-anywhere">{cut(n.text, 110)}</span>
      <span className="flex w-full items-center gap-2 text-xs text-wait-foreground/85 dark:text-muted-foreground">
        <AgentName name={n.agent} className="font-semibold" />
        <Ago at={n.at} />
        <Face name={n.agent} size="sm" className="ml-auto" />
      </span>
    </Button>
  )
}
