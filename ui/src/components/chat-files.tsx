import { FileTextIcon, MicIcon } from "lucide-react"
import { Attachment, AttachmentContent, AttachmentMedia, AttachmentTitle, AttachmentTrigger } from "@/components/ui/attachment"
import type { ChatFile } from "@/lib/files"

export function ChatFiles({ files }: { files: ChatFile[] }) {
  if (!files.length) return null
  return (
    <div className="flex flex-col gap-2 py-1">
      {files.map((f) =>
        f.kind === "image" ? (
          <Attachment key={f.url} orientation="vertical" className="w-56 text-foreground">
            <AttachmentMedia variant="image">
              <img src={f.url} alt={f.name} loading="lazy" />
            </AttachmentMedia>
            <AttachmentTrigger render={<a href={f.url} target="_blank" rel="noopener noreferrer" aria-label={`Open ${f.name} big`} />} />
          </Attachment>
        ) : f.kind === "audio" ? (
          <Attachment key={f.url} className="w-72 text-foreground">
            <AttachmentMedia>
              <MicIcon />
            </AttachmentMedia>
            <AttachmentContent>
              <audio controls preload="metadata" src={f.url} aria-label={f.name} className="w-full" />
            </AttachmentContent>
          </Attachment>
        ) : (
          <Attachment key={f.url} className="w-64 text-foreground">
            <AttachmentMedia>
              <FileTextIcon />
            </AttachmentMedia>
            <AttachmentContent>
              <AttachmentTitle>{f.name}</AttachmentTitle>
            </AttachmentContent>
            <AttachmentTrigger render={<a href={f.url} download={f.name} aria-label={`Get ${f.name}`} />} />
          </Attachment>
        ),
      )}
    </div>
  )
}
