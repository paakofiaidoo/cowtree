import { SendNote } from "@/components/send-note"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { act, useHub } from "@/data/hub"
import type { Agent } from "@/data/types"
import { useSend } from "@/state/forms"

const WHY = { chosen: "Chosen by hand.", work: "Taken from its work.", name: "Taken from its seat name." }

/** The project a chat belongs to; "auto" lets cowtree find it. */
export function ProjectPick({ agent }: { agent: Agent }) {
  const projects = useHub((s) => s.projects)
  const id = "project:" + agent.name
  const { note, sending, send } = useSend(id)
  if (!projects?.length) return null
  const name = projects.find((p) => p.key === agent.project)?.name
  const pick = (v: string) => send(() => act("project", { name: agent.name, project: v === "auto" ? "" : v }))
  return (
    <Field className="border-b px-5 py-4">
      <FieldLabel htmlFor={id}>Project</FieldLabel>
      <Select value={agent.project ?? ""} onValueChange={(v) => void pick(v as string)} disabled={sending}>
        <SelectTrigger id={id} className="w-full">
          <SelectValue>{name ?? "Choose a project"}</SelectValue>
        </SelectTrigger>
        <SelectContent alignItemWithTrigger={false} className="max-h-80">
          <SelectGroup>
            {projects.map((p) => (
              <SelectItem key={p.key} value={p.key}>
                {p.name}
              </SelectItem>
            ))}
            {agent.project_by === "chosen" && <SelectItem value="auto">Let cowtree find it</SelectItem>}
          </SelectGroup>
        </SelectContent>
      </Select>
      <FieldDescription>{agent.project_by ? WHY[agent.project_by] : "cowtree could not find it. Please choose."}</FieldDescription>
      <SendNote note={note} />
    </Field>
  )
}
