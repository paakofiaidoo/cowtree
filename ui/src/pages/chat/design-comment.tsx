import { PenToolIcon } from "lucide-react"
import { AgentName } from "@/components/face"
import { RichText } from "@/components/rich-text"
import { Hour } from "@/components/time"
import { Bubble, BubbleContent } from "@/components/ui/bubble"
import { Button } from "@/components/ui/button"
import { Message, MessageContent } from "@/components/ui/message"
import { toast } from "@/components/ui/toast"
import { openSpot } from "@/data/design"
import type { Message as Msg, Pin } from "@/data/types"
import { openPage } from "@/state/view"

export function OpenPin({ pin }: { pin: Pin }) {
  const go = () => openSpot(pin.file, pin).then(() => openPage("design"), (e: Error) => toast.add({ title: e.message, type: "error" }))
  return (
    <Button variant="outline" size="sm" className="my-1.5 text-foreground" onClick={() => void go()}>
      <PenToolIcon data-icon="inline-start" />
      Show in Design
    </Button>
  )
}

/** Scripts run in the editor too, so the label says where the words come from and not that the person said them. */
export function DesignComment({ m, pin }: { m: Msg; pin: Pin }) {
  return (
    <Message align="end" className="pt-3">
      <MessageContent>
        <Bubble variant="outline" align="end" className="max-w-[min(38rem,92%)]">
          <BubbleContent className="rounded-2xl rounded-tr-sm px-3.5 pt-2 pb-1.5 leading-snug">
            <p className="pb-0.5 text-sm">
              <span className="font-bold">{pin.layer === "canvas" ? pin.page : pin.layer}</span>
              <span className="text-muted-foreground">
                , comment in Design to <AgentName name={m.recipient} />
              </span>
            </p>
            <RichText text={pin.text} />
            <OpenPin pin={pin} />
            <p className="flex justify-end text-xs text-muted-foreground">
              <Hour at={m.at} />
            </p>
          </BubbleContent>
        </Bubble>
      </MessageContent>
    </Message>
  )
}
