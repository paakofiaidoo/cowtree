import { memo } from "react"
import { ReplyIcon } from "lucide-react"
import { cn } from "cn"
import { AgentName, Face, useHue } from "@/components/face"
import { ChatFiles } from "@/components/chat-files"
import { ProjectTag } from "@/components/product-tag"
import { RichText } from "@/components/rich-text"
import { Hour } from "@/components/time"
import { Bubble, BubbleContent } from "@/components/ui/bubble"
import { Button } from "@/components/ui/button"
import { Marker, MarkerContent } from "@/components/ui/marker"
import { Message, MessageAvatar, MessageContent } from "@/components/ui/message"
import { useHub } from "@/data/hub"
import { agentOf, projectIn } from "@/data/agents"
import type { Message as Msg } from "@/data/types"
import { replyTo } from "@/state/forms"
import { Quote } from "./quote"
import { DesignComment, OpenPin } from "./design-comment"
import { cut, said } from "@/lib/text"
import { splitFiles } from "@/lib/files"

type Props = { m: Msg; room: string; more: boolean }

export const ChatMessage = memo(function ChatMessage({ m, room, more }: Props) {
  const full = useHub((s) => said(agentOf(s, m.sender), m.text))
  const { text, files } = splitFiles(full)
  const hue = useHue(m.sender)
  // in the room of one seat or one project the head of the room says it already
  const project = useHub((s) => { const p = projectIn(s, m); return room === "all" || (room.startsWith("#") && "#" + p !== room) ? p : "" })
  if (m.sender === "system" && m.pin) return <DesignComment m={m} pin={m.pin} />
  if (m.sender === "system") {
    return (
      <Marker className="mx-auto max-w-xl justify-center py-2 text-center text-xs">
        <MarkerContent>
          {cut(m.text, 260)} <Hour at={m.at} />
        </MarkerContent>
      </Marker>
    )
  }
  const mine = m.sender === "user"
  const to = mine ? (room === "all" || room.startsWith("#")) && m.recipient !== room : room === "all" || m.recipient !== room
  return (
    <Message align={mine ? "end" : "start"} data-hue={hue} data-from={mine ? "me" : m.sender} className={more ? "pt-1" : "pt-3"}>
      {!mine && <MessageAvatar className="w-9 self-start bg-transparent">{!more && <Face name={m.sender} />}</MessageAvatar>}
      <MessageContent>
        <Bubble variant={mine ? "default" : "agent"} align={mine ? "end" : "start"} className="max-w-[min(38rem,92%)]">
          <BubbleContent className={cn("rounded-2xl px-3.5 pt-2 pb-1.5 leading-snug", !more && (mine ? "rounded-tr-sm" : "rounded-tl-sm"))}>
            {!mine && !more && (
              <p className="pb-0.5 text-sm">
                <AgentName name={m.sender} className="font-bold text-agent-name" />
                {to && (
                  <span className="text-foreground/70">
                    {" to "}
                    {m.recipient === "user" ? "you" : <AgentName name={m.recipient} />}
                  </span>
                )}
              </p>
            )}
            {mine && to && !more && (
              <p className="pb-0.5 text-xs opacity-85">
                to <AgentName name={m.recipient} />
              </p>
            )}
            {!!m.reply_to && <Quote id={m.reply_to} className={cn("mb-1 rounded-lg px-2.5 py-1.5", mine ? "bg-background/15" : "bg-background/40")} />}
            <ChatFiles files={files} />
            {m.pin && <p className="pb-1 text-xs text-foreground/70">{m.pin.done ? "Done: " : "Answer to: "}{cut(m.pin.text, 90)}</p>}
            {text && <RichText text={text} />}
            {m.pin && <OpenPin pin={m.pin} />}
            <p className={cn("flex items-center justify-end gap-2 text-xs", mine ? "opacity-85" : "text-foreground/70")}>
              {!!m.ask && <span>{m.closed ? "Question, answered" : "Question, open"}</span>}
              {project && !more && <ProjectTag project={project} />}
              <Button
                variant="ghost"
                size="xs"
                aria-label={`Reply to #${m.id}`}
                className="-my-1 mr-auto -ml-2 font-normal text-current hover:bg-background/20 hover:text-current dark:hover:bg-background/20"
                onClick={() => {
                  replyTo(room, m.id)
                  document.getElementById("say:" + room)?.focus()
                }}
              >
                <ReplyIcon data-icon="inline-start" />
                Reply
              </Button>
              <span className="tabular-nums">#{m.id}</span>
              <Hour at={m.at} />
            </p>
          </BubbleContent>
        </Bubble>
      </MessageContent>
    </Message>
  )
})
