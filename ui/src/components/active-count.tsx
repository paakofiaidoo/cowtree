import { cn } from "cn"
import { AgentName, Face } from "@/components/face"
import { useTick } from "@/components/time"
import { Button } from "@/components/ui/button"
import { DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuTrigger } from "@/components/ui/dropdown-menu"
import { openWork, people } from "@/data/agents"
import { useHub } from "@/data/hub"
import { plural } from "@/lib/text"
import { openChat } from "@/state/view"

/** A seat is awake when it gave a sign in the last ten minutes. */
const AWAKE = 600

export function ActiveCount() {
  useTick()
  const s = useHub((x) => x)
  const awake = people(s).filter((a) => a.tool !== "files" && Date.now() / 1000 - (a.seen ?? 0) < AWAKE)
  const busy = (name: string) => openWork(s, name).some((t) => t.stage === "progress")
  const idle = awake.filter((a) => !a.active && !busy(a.name))
  if (!awake.length) return null
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<Button variant="outline" className={cn("self-start", idle.length && "border-wait-line bg-wait-soft hover:bg-wait-soft")} />}>
        Working {awake.length - idle.length} / {awake.length} awake
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="max-h-80 w-64">
        <DropdownMenuGroup>
          <DropdownMenuLabel>{idle.length ? "Idle now" : "Nobody is idle"}</DropdownMenuLabel>
          {idle.map((a) => (
            <DropdownMenuItem key={a.name} onClick={() => openChat(a.name)}>
              <Face name={a.name} size="sm" />
              <AgentName name={a.name} className="min-w-0 flex-1 truncate" />
              <span className="text-muted-foreground">{plural(openWork(s, a.name).length, "open task", "open tasks")}</span>
            </DropdownMenuItem>
          ))}
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
