import { useMemo } from "react"
import { CheckCircle2Icon, CircleIcon, ListTodoIcon } from "lucide-react"
import { Card, CardContent } from "@/components/ui/card"
import { Trace, TraceCollapsible, TraceCollapsibleContent, TraceCollapsibleTrigger, TraceIcon, TraceLine, TraceTitle } from "@/components/ui/trace"
import { nameOf } from "@/data/agents"
import { useHub } from "@/data/hub"

/** The work of the seat you write to: what is left, and the last things it finished. */
export function SeatList({ room }: { room: string }) {
  const work = useHub((s) => s.work)
  const name = useHub((s) => nameOf(s, room))
  const tasks = useMemo(() => {
    const own = work.filter((t) => t.agent === room)
    return [...own.filter((t) => t.status === "open" || t.status === "back"), ...own.filter((t) => t.status === "done" || t.status === "accepted").slice(-3)]
  }, [work, room])
  if (!tasks.length) return null
  const left = tasks.filter((t) => t.status === "open" || t.status === "back").length
  return (
    <Card size="sm" className="mx-3 mb-2 max-h-48 shrink-0 overflow-y-auto scrollbar-thin md:mx-6">
      <CardContent>
        <Trace>
          <TraceCollapsible>
            <TraceCollapsibleTrigger>
              <TraceLine>
                <TraceIcon>
                  <ListTodoIcon />
                </TraceIcon>
                <TraceTitle>
                  {name}'s list: {left} to do, {tasks.length - left} done
                </TraceTitle>
              </TraceLine>
            </TraceCollapsibleTrigger>
            <TraceCollapsibleContent>
              <Trace>
                {tasks.map((t) => (
                  <TraceLine key={t.id}>
                    <TraceIcon>{t.status === "open" || t.status === "back" ? <CircleIcon /> : <CheckCircle2Icon />}</TraceIcon>
                    <TraceTitle>{t.title || t.text}</TraceTitle>
                  </TraceLine>
                ))}
              </Trace>
            </TraceCollapsibleContent>
          </TraceCollapsible>
        </Trace>
      </CardContent>
    </Card>
  )
}
