import type { FormEvent } from "react"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Textarea } from "@/components/ui/textarea"
import { act } from "@/data/hub"
import type { Stage } from "@/data/types"
import { useDraft, useSend } from "@/state/forms"
import { view } from "@/state/view"
import { sendOnEnter } from "../chat/compose"

export function AddCard({ stage }: { stage: Stage }) {
  const [text, setText] = useDraft("newt", "")
  const { note, sending, say, send } = useSend("add")
  const close = () => {
    say(null)
    view.set({ adding: "" })
  }
  async function go(e?: FormEvent) {
    e?.preventDefault()
    if (!text.trim()) {
      say({ ok: false, text: "Write what should be done first." })
      document.getElementById("newt")?.focus()
      return
    }
    if (await send(() => act("add", { text: text.trim(), stage, product: view.get().byProduct }), "", ["newt"])) close()
  }
  return (
    <form noValidate data-form="add" onSubmit={go} className="flex shrink-0 flex-col gap-2 rounded-lg border border-ring bg-card p-2">
      <Textarea
        id="newt"
        autoFocus
        maxLength={2000}
        aria-label="New work"
        aria-invalid={note?.ok === false && !text.trim()}
        placeholder="What should be done?"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={sendOnEnter(() => void go())}
      />
      <SendNote note={note} />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={sending}>
          Add
        </Button>
        <Button variant="ghost" size="sm" onClick={close}>
          Close
        </Button>
      </div>
    </form>
  )
}
