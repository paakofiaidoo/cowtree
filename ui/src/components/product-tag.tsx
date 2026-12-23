import { HUES } from "@/data/agents"
import { Badge } from "@/components/ui/badge"

const hueOf = (name: string) => [...name].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % HUES

export function ProductTag({ name }: { name: string }) {
  return (
    <Badge variant="product" data-hue={hueOf(name)}>
      {name}
    </Badge>
  )
}
