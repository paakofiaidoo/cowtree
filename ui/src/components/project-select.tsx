import { FolderIcon } from "lucide-react"
import { cn } from "cn"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { useHub } from "@/data/hub"
import { setProject, view } from "@/state/view"

export function ProjectSelect({ className }: { className?: string }) {
  const projects = useHub((s) => s.projects)
  const chosen = view.use((v) => v.project)
  if (!projects?.length) return null
  return (
    <Select value={chosen || "all"} onValueChange={(v) => setProject(v === "all" ? "" : (v as string))}>
      <SelectTrigger aria-label="Project" className={cn("w-full bg-muted/60", className)}>
        <FolderIcon />
        <SelectValue>{projects.find((p) => p.key === chosen)?.name ?? "All projects"}</SelectValue>
      </SelectTrigger>
      <SelectContent alignItemWithTrigger={false} className="max-h-80">
        <SelectGroup>
          <SelectItem value="all">All projects</SelectItem>
          {projects.map((p) => (
            <SelectItem key={p.key} value={p.key}>
              {p.name}
            </SelectItem>
          ))}
        </SelectGroup>
      </SelectContent>
    </Select>
  )
}
