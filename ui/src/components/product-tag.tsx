import { HUES, nameOf } from "@/data/agents"
import { useHub } from "@/data/hub"
import { Badge } from "@/components/ui/badge"

const hueOf = (name: string) => [...name].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % HUES

export function ProductTag({ name }: { name: string }) {
  return (
    <Badge variant="product" data-hue={hueOf(name)}>
      {name}
    </Badge>
  )
}

/** The tag of a project by its key, the same on a chat and on a message. */
export function ProjectTag({ project }: { project: string }) {
  return <ProductTag name={useHub((s) => nameOf(s, "#" + project).replace(/^#/, ""))} />
}
