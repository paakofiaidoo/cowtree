import { useEffect, useState, type FormEvent, type KeyboardEvent } from "react"
import { SendHorizontalIcon } from "lucide-react"
import { SendNote } from "@/components/send-note"
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupTextarea } from "@/components/ui/input-group"
import { Label } from "@/components/ui/label"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { act, useHub } from "@/data/hub"
import { nameOf } from "@/data/agents"
import { useDraft, useSend } from "@/state/forms"
import { view } from "@/state/view"

export const sendOnEnter = (go: () => void) => (e: KeyboardEvent) => {
  if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return
  e.preventDefault()
  go()
}

export function Compose({ room }: { room: string }) {
  const all = room === "all"
  const channel = room.startsWith("#")
  const box = "say:" + room
  const name = useHub((s) => nameOf(s, room))
  const [text, setText] = useDraft(box, "")
  const [order, setOrder] = useDraft("order:" + room, !all)
  const { note, sending, say, send } = useSend("say")
  const show = view.use((v) => v.show)
  const [everyone, setEveryone] = useState(false)

  // Not on a touch screen, where the keyboard would cover the messages, and never away from a field in use.
  useEffect(() => {
    if (document.activeElement?.matches("input, textarea") || !matchMedia("(pointer: fine)").matches) return
    document.getElementById(box)?.focus({ preventScroll: true })
  }, [box, show])

  function go(e?: FormEvent) {
    e?.preventDefault()
    const t = text.trim()
    if (!t) {
      say({ ok: false, text: "Write your message first." })
      document.getElementById(box)?.focus()
      return
    }
    if (order && !channel) void send(() => act("order", { text: t, to: all ? "" : room }), "Saved as an order. It stays open until it is done and checked.", [box])
    else void send(() => act("say", { text: t, to: room, everyone }), all ? "" : `Sent to ${name}.`, [box]).then((done) => all && done?.said && say({ ok: true, text: done.said }))
  }

  return (
    <form noValidate onSubmit={go} className="shrink-0 px-3 pb-3 md:px-6 md:pb-5" data-form="say">
      <SendNote note={note} className="px-1 pb-2" />
      <InputGroup className="rounded-2xl bg-card dark:bg-card">
        <InputGroupTextarea
          id={box}
          rows={1}
          maxLength={2000}
          aria-label="Message"
          aria-invalid={note?.ok === false && !text.trim()}
          placeholder={`Write to ${name}`}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={sendOnEnter(go)}
          className="max-h-44 min-h-12 px-4 pt-3.5 pb-1 text-base md:text-base"
        />
        <InputGroupAddon align="block-end" className="justify-between px-3 pb-2.5 pl-4">
          {all && (
            <Label className="flex items-center gap-2.5 font-normal text-foreground">
              <Switch checked={everyone} onCheckedChange={setEveryone} />
              Wake every seat
            </Label>
          )}
          {channel ? (
            <span />
          ) : (
            <Label className="flex items-center gap-2.5 font-normal text-foreground">
              <Switch checked={order} onCheckedChange={setOrder} />
              Keep as an order
            </Label>
          )}
          <InputGroupButton type="submit" variant="default" size="sm" className="h-9 px-4" disabled={sending}>
            {sending ? <Spinner data-icon="inline-start" /> : <SendHorizontalIcon data-icon="inline-start" />}
            Send
          </InputGroupButton>
        </InputGroupAddon>
      </InputGroup>
    </form>
  )
}
