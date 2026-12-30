// cowtree: what Play knows of a screen. Its `links` say where a tap goes, and the layer with `view` is the part the app shows.
import type { SceneGraph, SceneNode } from '@open-pencil/scene-graph'

/** Left, top, width and height, as parts of the shown layer. */
type Place = [number, number, number, number]
export type Link = { to: SceneNode; at?: Place }

const kept = (node: SceneNode, key: string) => node.pluginData.find((entry) => entry.key === key)?.value

/** The layer to show: the screen itself when no layer in it is named as its view. */
export function viewOf(graph: SceneGraph, screen: SceneNode): SceneNode {
  const look = (node: SceneNode, depth: number): SceneNode | undefined => {
    if (kept(node, 'view')) return node
    if (depth > 3) return undefined
    for (const child of graph.getChildren(node.id)) {
      const found = look(child, depth + 1)
      if (found) return found
    }
    return undefined
  }
  return look(screen, 0) ?? screen
}

/** The width the app shows it at: a number in `view`, for a phone picture that is larger than the phone. */
export const widthOf = (view: SceneNode) => {
  const said = Number(kept(view, 'view'))
  return said >= 100 ? said : view.width
}

const TALL = 4000
export type Part = { id: string; scale: number; at: Place }

/** The pictures of a layer. One picture of a very tall layer cannot be drawn, so each layer in it is one. */
export function partsOf(graph: SceneGraph, view: SceneNode): Part[] {
  const { width, height } = view
  const inside = graph.getChildren(view.id)
  const covered = inside.reduce((sum, child) => sum + child.height, 0) >= height * 0.95
  if (height > TALL && covered && inside.every((child) => child.height <= TALL)) {
    return inside.map((child) => ({
      id: child.id,
      scale: 1,
      at: [child.x / width, child.y / height, child.width / width, child.height / height]
    }))
  }
  return [{ id: view.id, scale: Math.min(2, (TALL * 2) / height), at: [0, 0, 1, 1] }]
}

const isPlace = (at: unknown): at is Place => Array.isArray(at) && at.length === 4 && at.every((n) => Number.isFinite(n))

export function linksOf(graph: SceneGraph, screen: SceneNode, screens: Iterable<string>): Link[] {
  let said: unknown
  try {
    said = JSON.parse(kept(screen, 'links') ?? '[]')
  } catch {
    return []
  }
  if (!Array.isArray(said) || !said.length) return []
  const byName = new Map<string, SceneNode>()
  for (const id of screens) {
    const node = graph.getNode(id)
    const name = node && kept(node, 'screen')
    if (name && !byName.has(name)) byName.set(name, node)
  }
  return said.flatMap((link: { to?: string; at?: unknown }) => {
    const to = byName.get(link?.to ?? '')
    if (!to || to.id === screen.id) return []
    return isPlace(link.at) ? [{ to, at: link.at }] : [{ to }]
  })
}

export const placeOf = ([left, top, width, height]: Place) => ({
  left: `${left * 100}%`,
  top: `${top * 100}%`,
  width: `${width * 100}%`,
  height: `${height * 100}%`
})

export const screenBy = (graph: SceneGraph, ids: string[], page: string) => ids.find((id) => graph.pageOf(id) === page)
