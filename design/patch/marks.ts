// cowtree: the person's marks on screens, kept as the editor's own statuses. A mark is no approval.
import { createEventHook, createGlobalState } from '@vueuse/core'
import { computed } from 'vue'

import type { SceneGraph, SceneNode } from '@open-pencil/scene-graph'
import { parseColor } from '@open-pencil/scene-graph/color'
import { commentAnchor } from '@open-pencil/scene-graph/comments'
import { statusPlacement, type StatusState } from '@open-pencil/scene-graph/statuses'

import { useComments } from '@/app/comments/use'
import { useActiveEditorStoreRef, type EditorStore } from '@/app/editor/active-store'

export type Mark = 'ok' | 'change' | 'again'
export type Counts = { ok: number; change: number; again: number; all: number }

const STATES: StatusState[] = [
  { id: 'ok', name: 'OK', color: parseColor('#14ae5c') },
  { id: 'change', name: 'Change', color: parseColor('#e8590c') },
  { id: 'again', name: 'Look again', color: parseColor('#0d99ff') }
]
const isMark = (status: string | null): status is Mark => STATES.some((state) => state.id === status)
const named = (node: SceneNode) => node.pluginData.some((entry) => entry.key === 'screen')

/** The frames on a page or in its sections. When some carry a `screen` id, only those are screens. */
function screensOf(graph: SceneGraph): SceneNode[] {
  const found: SceneNode[] = []
  const walk = (parent: SceneNode) => {
    for (const node of graph.getChildren(parent.id)) {
      if (node.type === 'SECTION') walk(node)
      else if (node.type === 'FRAME') found.push(node)
    }
  }
  graph.getPages().forEach(walk)
  const own = found.filter(named)
  return own.length ? own : found
}

const marked = createEventHook<EditorStore>()
export const onMarked = marked.on

export const useMarks = createGlobalState(() => {
  const storeRef = useActiveEditorStoreRef()
  const screens = computed(() => {
    const store = storeRef.value
    void store?.state.sceneVersion
    return new Map(store ? screensOf(store.graph).map((node) => [node.id, node.status]) : [])
  })
  /** By page and by section. */
  const counts = computed(() => {
    const all = new Map<string, Counts>()
    const graph = storeRef.value?.graph
    for (const [id, status] of screens.value) {
      for (let up = graph?.getNode(id)?.parentId; up && up !== graph?.rootId; up = graph?.getNode(up)?.parentId) {
        const sum = all.get(up) ?? { ok: 0, change: 0, again: 0, all: 0 }
        sum.all++
        if (isMark(status)) sum[status]++
        all.set(up, sum)
      }
    }
    return all
  })
  /** The screens the selection is in. */
  const selected = computed(() => {
    const store = storeRef.value
    const ids = new Set<string>()
    for (const id of store?.state.selectedIds ?? []) {
      const screen = screenOf(id)
      if (screen) ids.add(screen.id)
    }
    return [...ids].flatMap((id) => store?.graph.getNode(id) ?? [])
  })

  const name = computed(() =>
    selected.value.length > 1 ? `${selected.value.length} screens` : (selected.value[0]?.name ?? '')
  )
  /** The mark they share. */
  const now = computed(() => {
    const all = new Set(selected.value.map((node) => node.status))
    return all.size === 1 ? [...all][0] : null
  })
  const pageId = computed(() => storeRef.value?.state.currentPageId)
  const screenOf = (id: string | null | undefined) =>
    id ? storeRef.value?.graph.closest(id, (node) => screens.value.has(node.id)) : undefined

  function mark(status: Mark | null) {
    const store = storeRef.value
    const nodes = selected.value.filter((node) => store && statusPlacement(store.graph, node) === 'ok')
    if (!store || !nodes.length) return
    const { states } = store.statusWorkflow()
    const missing = STATES.filter((state) => !states.some((known) => known.id === state.id))
    if (missing.length) {
      const used = new Set([...store.graph.getAllNodes()].flatMap((node) => node.status ?? []))
      // Statuses nobody used make room, so the person sees only the marks.
      store.setStatusWorkflow({ states: [...STATES, ...states.filter((state) => used.has(state.id) && !isMark(state.id))] })
    }
    store.setStatus(nodes.map((node) => node.id), status)
    void marked.trigger(store)
    if (status === 'change' && nodes.length === 1) ask(store, nodes[0])
  }

  /** Opens an empty comment on the screen, so the person can say what must change. */
  function ask(store: EditorStore, node: SceneNode) {
    const { x, y } = store.graph.getAbsolutePosition(node.id)
    const pageId = store.state.currentPageId
    const spots = [0.02, 0.05, 0.1, 0.2, 0.35, 0.5].map((part) => ({ x: x + node.width * 0.9, y: y + node.height * part }))
    const at = spots.find((spot) => commentAnchor(store.graph, pageId, spot).nodeId === node.id) ?? spots[0]
    useComments().startDraft({ pageId, ...at })
  }

  /** Writes a comment on the selected screen, with no card on the canvas. */
  function say(text: string) {
    const store = storeRef.value
    if (!store || selected.value.length !== 1) return
    ask(store, selected.value[0])
    useComments().addThread(text)
    useComments().closeCard()
  }

  return { screens, counts, selected, name, now, pageId, screenOf, mark, say }
})

/**
 * Runs a script of an agent. A screen it changed asks for a new look, and a mark it set itself does not stay:
 * marks are the person's.
 */
export async function keepMarks<T>(store: EditorStore, run: () => Promise<T>): Promise<T> {
  const { graph } = store
  const before = new Map(screensOf(graph).map((node) => [node.id, node.status]))
  const touched = new Set<string>()
  const touch = (id: string | null | undefined) => {
    const screen = id ? graph.closest(id, (node) => before.has(node.id)) : undefined
    if (screen) touched.add(screen.id)
  }
  const stop = graph.onNodeEvents({
    created: (node) => touch(node.id),
    updated: (id, changes) => Object.keys(changes).some((key) => key !== 'status' && key !== 'pluginData') && touch(id),
    deleted: (_id, parent) => touch(parent),
    reparented: (id, from, to) => [id, from, to].forEach(touch),
    reordered: (id) => touch(id)
  })
  try {
    return await run()
  } finally {
    stop()
    for (const node of screensOf(graph)) {
      const was = before.get(node.id) ?? null
      const now = isMark(was) && touched.has(node.id) ? 'again' : isMark(was) || isMark(node.status) ? was : node.status
      if (now !== node.status) graph.updateNode(node.id, { status: now })
    }
    store.requestRender()
  }
}
