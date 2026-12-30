import { useMemo } from "react"
import { ArrowLeftIcon, PanelRightIcon } from "lucide-react"
import { Face } from "@/components/face"
import { ProjectTag } from "@/components/product-tag"
import { useTick } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Marker, MarkerContent } from "@/components/ui/marker"
import {
  MessageScroller,
  MessageScrollerButton,
  MessageScrollerContent,
  MessageScrollerItem,
  MessageScrollerProvider,
  MessageScrollerViewport,
} from "@/components/ui/message-scroller"
import { useHub } from "@/data/hub"
import { agentOf, inProject, inRoom, nameOf, needs, nowText, people, presence } from "@/data/agents"
import type { HubState, Message } from "@/data/types"
import { dayName } from "@/lib/text"
import { view } from "@/state/view"
import { ChatMessage } from "./chat-message"
import { SeatList } from "./seat-list"
import { Compose } from "./compose"
import { NeedCard } from "./need-card"

type Line = { m: Message; day: string; more: boolean }

/** Messages of one sender that follow each other within 15 minutes stand as one group. */
function linesOf(s: HubState, room: string): Line[] {
  const wide = room === "all" || room.startsWith("#")
  const list = s.messages.filter((m) => inRoom(s, m, room) && (wide || !(m.ask && !m.closed && m.recipient === "user")))
  return list.map((m, i) => {
    const before = list[i - 1]
    const newDay = !before || new Date(before.at * 1000).toDateString() !== new Date(m.at * 1000).toDateString()
    const more = !newDay && before.sender === m.sender && before.recipient === m.recipient && m.at - before.at < 900
    return { m, day: newDay ? dayName(m.at) : "", more }
  })
}

export function Room({ room, onDetails }: { room: string; onDetails: () => void }) {
  const all = room === "all"
  const s = useHub((x) => x)
  const lines = useMemo(() => linesOf(s, room), [s, room])
  const waits = useMemo(() => (all || room.startsWith("#") ? [] : needs(s, room)), [s, room, all])
  return (
    <section aria-label="Messages" className="flex min-h-0 min-w-0 flex-1 flex-col bg-room">
      <RoomHead room={room} onDetails={onDetails} />
      <MessageScrollerProvider autoScroll defaultScrollPosition="end">
        <MessageScroller className="min-h-0 flex-1">
          <MessageScrollerViewport aria-label="Messages" className="scroll-fade-none">
            <MessageScrollerContent className="gap-0 px-3 pt-4 pb-3 md:px-6">
              {(all || room.startsWith("#")) && s.total > s.messages.length && (
                <Marker className="justify-center text-center">
                  <MarkerContent>The last messages. Use the search for older ones.</MarkerContent>
                </Marker>
              )}
              {!lines.length && !waits.length && (
                <Marker className="justify-center">
                  <MarkerContent>{all ? "No messages yet." : `No messages ${room.startsWith("#") ? "in" : "with"} ${nameOf(s, room)} yet.`}</MarkerContent>
                </Marker>
              )}
              {lines.map(({ m, day, more }) => (
                <MessageScrollerItem key={m.id} messageId={String(m.id)} className="[contain-intrinsic-size:auto_5.5rem]">
                  {day && (
                    <Marker className="justify-center pt-4 pb-1">
                      <MarkerContent>{day}</MarkerContent>
                    </Marker>
                  )}
                  <ChatMessage m={m} room={room} more={more} />
                </MessageScrollerItem>
              ))}
              {waits.map((n) => (
                <MessageScrollerItem key={n.key} messageId={n.key} className="[contain-intrinsic-size:auto_20rem]">
                  <NeedCard need={n} />
                </MessageScrollerItem>
              ))}
            </MessageScrollerContent>
          </MessageScrollerViewport>
          <MessageScrollerButton />
        </MessageScroller>
      </MessageScrollerProvider>
      <SeatList room={room} />
      <Compose room={room} />
    </section>
  )
}

function RoomHead({ room, onDetails }: { room: string; onDetails: () => void }) {
  useTick()
  const name = useHub((s) => (room === "all" ? "Everyone" : nameOf(s, room)))
  const project = useHub((s) => agentOf(s, room)?.project ?? "")
  const now = useHub((s) => {
    const working = (project = "") => people(s).filter((a) => presence(a) === "on" && inProject(s, a.name, project)).length + " working now"
    if (room.startsWith("#")) return `All chats of this project, ${working(room.slice(1))}`
    if (room === "all") return working()
    const a = agentOf(s, room)
    return a ? nowText(a) : ""
  })
  return (
    <header className="flex h-16 shrink-0 items-center gap-3 border-b bg-card px-3 md:px-6">
      <Button variant="ghost" size="icon-lg" className="-ml-1 md:hidden" aria-label="Back to the chats" onClick={() => view.set({ show: "list", hits: null, query: "" })}>
        <ArrowLeftIcon />
      </Button>
      <Face name={room} dot />
      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-center gap-2">
          <h2 className="truncate leading-tight font-bold">{name}</h2>
          {project && <ProjectTag project={project} />}
        </div>
        <p className="truncate text-xs text-muted-foreground">{now}</p>
      </div>
      <Button variant="ghost" size="icon" className="xl:hidden" aria-label="Details" onClick={onDetails}>
        <PanelRightIcon />
      </Button>
    </header>
  )
}
