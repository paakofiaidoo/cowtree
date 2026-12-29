import { useState } from "react"
import { SmartphoneIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { InputGroupButton } from "@/components/ui/input-group"
import { Spinner } from "@/components/ui/spinner"
import { toast } from "@/components/ui/toast"
import { nameOf } from "@/data/agents"
import { act, hub, useHub } from "@/data/hub"
import type { PhoneCode } from "@/data/types"

const failed = (e: unknown) => void toast.add({ title: e instanceof Error ? e.message : "It did not work. Try again.", type: "error" })
const stop = () => act("phone", { what: "stop" }).catch(failed)

/** Shows the code of a link that takes photos for this chat. The code goes when the phone has opened it. */
export function PhoneButton({ room }: { room: string }) {
  const name = useHub((s) => nameOf(s, room))
  const seen = useHub((s) => s.phone?.room === room && s.phone.seen)
  const [code, setCode] = useState<PhoneCode | null>(null)
  const [busy, setBusy] = useState(false)
  const [again, setAgain] = useState(false)

  async function show() {
    setBusy(true)
    setAgain(seen)
    try {
      setCode((await act("phone", { what: "open", room })).code ?? null)
    } catch (e) {
      failed(e)
    }
    setBusy(false)
  }
  function close() {
    setCode(null)
    const phone = hub().phone
    if (phone?.room === room && !phone.seen) void stop()
  }
  if (code && seen && !again) setCode(null)

  return (
    <>
      <InputGroupButton type="button" size="sm" variant="outline" className="h-8 rounded-full px-3" disabled={busy} onClick={() => void show()}>
        {busy ? <Spinner data-icon="inline-start" /> : <SmartphoneIcon data-icon="inline-start" />}
        Phone camera
      </InputGroupButton>
      <Dialog open={!!code} onOpenChange={(on) => !on && close()}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Send photos from your phone</DialogTitle>
            <DialogDescription>Scan this with the phone camera. The phone must be on the same WiFi.</DialogDescription>
          </DialogHeader>
          {code && (
            <svg role="img" aria-label="Code to scan" viewBox={`-4 -4 ${code.size + 8} ${code.size + 8}`} shapeRendering="crispEdges" className="mx-auto w-60 rounded-md bg-white">
              <path d={code.path} fill="black" />
            </svg>
          )}
          <p className="text-center text-sm text-muted-foreground">The link can only send photos to {name}. It closes when you press Stop, or after 8 hours.</p>
          <DialogFooter>
            <Button variant="outline" onClick={close}>
              {again ? "Close" : "Cancel"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}

export function PhoneOn({ room }: { room: string }) {
  const on = useHub((s) => s.phone?.room === room && s.phone.seen)
  if (!on) return null
  return (
    <div role="status" className="flex items-center gap-2 px-1 pb-2 text-sm">
      <SmartphoneIcon className="size-4 shrink-0 text-online" />
      <span>Your phone sends photos to this chat.</span>
      <Button type="button" variant="outline" size="sm" className="ml-auto" onClick={() => void stop()}>
        Stop
      </Button>
    </div>
  )
}
