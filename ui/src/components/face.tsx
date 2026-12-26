import { memo } from "react"
import { cn } from "cn"
import { Avatar, AvatarBadge, AvatarFallback } from "@/components/ui/avatar"
import { useHub } from "@/data/hub"
import { agentOf, HUES, nameOf, presence } from "@/data/agents"

const DOT = { on: "bg-online", limit: "bg-wait", quiet: "bg-offline", new: "bg-offline" }
const SIZE = { sm: "size-6 text-[0.6875rem]", md: "size-9 text-sm", lg: "size-11 text-base", xl: "size-16 text-xl" }

export const useHue = (name: string) =>
  useHub((s) => {
    const a = agentOf(s, name)
    return a ? a.n % HUES : undefined
  })

type Props = { name: string; size?: keyof typeof SIZE; dot?: boolean; className?: string }

/** The face of an agent: two letters on its own colour. The name always stands beside it as text. */
export const Face = memo(function Face({ name, size = "md", dot = false, className }: Props) {
  const label = useHub((s) => (name === "all" ? "All" : name.startsWith("#") ? "#" : name ? nameOf(s, name).slice(0, 2) : "?"))
  const state = useHub((s) => {
    const a = agentOf(s, name)
    return a ? presence(a) : undefined
  })
  return (
    <Avatar data-hue={useHue(name)} aria-hidden="true" className={cn(SIZE[size], "after:hidden", className)}>
      <AvatarFallback className={cn("text-[1em] font-bold", state ? "bg-agent text-white" : name === "all" ? "bg-foreground text-background" : name === "user" ? "bg-primary text-primary-foreground" : "")}>
        {label}
      </AvatarFallback>
      {dot && state && <AvatarBadge className={cn("size-3! ring-card", DOT[state])} />}
    </Avatar>
  )
})

export function AgentName({ name, className }: { name: string; className?: string }) {
  return <span className={className}>{useHub((s) => nameOf(s, name))}</span>
}
