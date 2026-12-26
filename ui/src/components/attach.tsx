import { useRef, useState } from "react"
import { MicIcon, PlusIcon, SquareIcon, XIcon } from "lucide-react"
import { Attachment, AttachmentAction, AttachmentActions, AttachmentContent, AttachmentGroup, AttachmentTitle } from "@/components/ui/attachment"
import { Input } from "@/components/ui/input"
import { InputGroupButton } from "@/components/ui/input-group"
import { Spinner } from "@/components/ui/spinner"
import { toast } from "@/components/ui/toast"
import { upload } from "@/data/api"
import type { Upload } from "@/data/types"

const LIMIT = 5 * 1024 * 1024
const MOST = 5

const failed = (e: unknown) => toast.add({ title: e instanceof Error ? e.message : "The file did not go up.", type: "error" })

export function useFiles() {
  const [files, setFiles] = useState<Upload[]>([])
  const [busy, setBusy] = useState(0)
  async function add(data: Blob, name: string) {
    if (data.size > LIMIT) return failed(new Error(`${name} is over 5 MB.`))
    setBusy((n) => n + 1)
    try {
      const up = await upload(data, name)
      setFiles((all) => (all.length < MOST ? [...all, up] : all))
    } catch (e) {
      failed(e)
    }
    setBusy((n) => n - 1)
  }
  return { files, busy: busy > 0, add, remove: (file: string) => setFiles((all) => all.filter((f) => f.file !== file)), clear: () => setFiles([]) }
}

type Files = ReturnType<typeof useFiles>

export function Chosen({ files }: { files: Files }) {
  if (!files.files.length && !files.busy) return null
  return (
    <AttachmentGroup>
      {files.files.map((f) => (
        <Attachment key={f.file} size="sm">
          <AttachmentContent>
            <AttachmentTitle>{f.name}</AttachmentTitle>
          </AttachmentContent>
          <AttachmentActions>
            <AttachmentAction type="button" aria-label={`Remove ${f.name}`} onClick={() => files.remove(f.file)}>
              <XIcon />
            </AttachmentAction>
          </AttachmentActions>
        </Attachment>
      ))}
      {files.busy && <Spinner className="self-center" />}
    </AttachmentGroup>
  )
}

export function AttachButtons({ files }: { files: Files }) {
  const pick = useRef<HTMLInputElement>(null)
  const recorder = useRef<MediaRecorder | null>(null)
  const [recording, setRecording] = useState(false)

  async function talk() {
    if (recorder.current) return recorder.current.stop()
    try {
      const sound = await navigator.mediaDevices.getUserMedia({ audio: true })
      const r = new MediaRecorder(sound)
      const parts: Blob[] = []
      r.ondataavailable = (e) => parts.push(e.data)
      r.onstop = () => {
        sound.getTracks().forEach((t) => t.stop())
        recorder.current = null
        setRecording(false)
        void files.add(new Blob(parts, { type: r.mimeType }), "Voice note")
      }
      recorder.current = r
      r.start()
      setRecording(true)
    } catch {
      failed(new Error("The browser gave no microphone."))
    }
  }

  return (
    <div className="flex items-center gap-1">
      <Input
        ref={pick}
        type="file"
        multiple
        className="hidden"
        tabIndex={-1}
        onChange={(e) => {
          for (const f of [...(e.target.files ?? [])].slice(0, MOST)) void files.add(f, f.name)
          e.target.value = ""
        }}
      />
      <InputGroupButton type="button" size="icon-sm" variant="outline" className="rounded-full" aria-label="Add a picture or file" onClick={() => pick.current?.click()}>
        <PlusIcon />
      </InputGroupButton>
      <InputGroupButton type="button" size="icon-sm" variant={recording ? "destructive" : "ghost"} className="rounded-full" aria-label={recording ? "Stop the voice note" : "Record a voice note"} onClick={() => void talk()}>
        {recording ? <SquareIcon /> : <MicIcon />}
      </InputGroupButton>
    </div>
  )
}
