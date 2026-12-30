import { useEffect, useState, type FormEvent, type KeyboardEvent } from "react"
import { SendHorizontalIcon, XIcon } from "lucide-react"
import { AttachButtons, Chosen, useFiles } from "@/components/attach"
import { PhoneButton, PhoneOn } from "@/components/phone-camera"
import { SendNote } from "@/components/send-note"
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupTextarea } from "@/components/ui/input-group"
import { Label } from "@/components/ui/label"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { act, hub, useHub } from "@/data/hub"
import { nameOf } from "@/data/agents"
import { replyTo, useDraft, useReply, useSend } from "@/state/forms"
import { answerRoom, Quote } from "./quote"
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
  const [order, setOrder] = useDraft("order:" + room, false)
  const { note, sending, say, send } = useSend("say")
  const show = view.use((v) => v.show)
  const [everyone, setEveryone] = useState(false)
  const files = useFiles()
  const reply = useReply(room)

  // Not on a touch screen, where the keyboard would cover the messages, and never away from a field in use.
  useEffect(() => {
    if (document.activeElement?.matches("input, textarea") || !matchMedia("(pointer: fine)").matches) return
    document.getElementById(box)?.focus({ preventScroll: true })
  }, [box, show])

  function go(e?: FormEvent) {
    e?.preventDefault()
    const t = text.trim()
    if (!t && !files.files.length) {
      say({ ok: false, text: "Write your message first." })
      document.getElementById(box)?.focus()
      return
    }
    if (files.busy) return
    // A file goes with a plain message; an order is words only.
    if (order && !channel && !reply && !files.files.length) void send(() => act("order", { text: t, to: all ? "" : room }), "Saved as an order. It stays open until it is done and checked.", [box, "order:" + room])
    else
      {
      const first = reply ? hub().messages.find((m) => m.id === reply) : undefined
      const to = first && (all || channel) ? answerRoom(first) : room
      void send(() => act("say", { text: t, to, everyone, files: files.files, ...(reply ? { reply } : {}) }), all && !reply ? "" : `Sent to ${nameOf(hub(), to)}.`, [box, "reply:" + room]).then((done) => {
        if (!done) return
        files.clear()
        if (all && !reply && done.said) say({ ok: true, text: done.said })
      })
    }
  }

  return (
    <form noValidate onSubmit={go} className="shrink-0 px-3 pb-3 md:px-6 md:pb-5" data-form="say">
      <SendNote note={note} className="px-1 pb-2" />
      <PhoneOn room={room} />
      <InputGroup className="rounded-2xl bg-card dark:bg-card">
        {!!reply && (
          <InputGroupAddon align="block-start" className="items-center justify-between gap-2 px-4">
            <Quote id={reply} className="min-w-0 flex-1 truncate text-foreground" />
            <InputGroupButton size="icon-xs" aria-label="Do not reply to this message" onClick={() => replyTo(room, 0)}>
              <XIcon />
            </InputGroupButton>
          </InputGroupAddon>
        )}
        {(files.files.length > 0 || files.busy) && (
          <InputGroupAddon align="block-start" className="px-3">
            <Chosen files={files} />
          </InputGroupAddon>
        )}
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
          onPaste={(e) => {
            const pasted = [...e.clipboardData.files]
            if (!pasted.length) return
            e.preventDefault()
            for (const f of pasted) void files.add(f, f.name || "Picture")
          }}
          className="max-h-44 min-h-12 px-4 pt-3.5 pb-1 text-base md:text-base"
        />
        <InputGroupAddon align="block-end" className="flex-wrap justify-between gap-y-2 px-3 pb-2.5">
          <div className="flex items-center gap-1">
            <AttachButtons files={files} />
            <PhoneButton room={room} />
          </div>
          {all && !reply && (
            <Label className="flex items-center gap-2.5 font-normal text-foreground">
              <Switch checked={everyone} onCheckedChange={setEveryone} />
              Wake every seat
            </Label>
          )}
          {channel || reply ? (
            <span />
          ) : (
            <Label className="flex items-center gap-2.5 font-normal text-foreground">
              <Switch checked={order} onCheckedChange={setOrder} />
              Keep as an order
            </Label>
          )}
          <InputGroupButton type="submit" variant="default" size="sm" className="ml-auto h-9 px-4" disabled={sending || files.busy}>
            {sending ? <Spinner data-icon="inline-start" /> : <SendHorizontalIcon data-icon="inline-start" />}
            Send
          </InputGroupButton>
        </InputGroupAddon>
      </InputGroup>
    </form>
  )
}
