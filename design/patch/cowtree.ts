// cowtree: opens the file of ?design=<ticket> and saves it back through cowtree. See design/FORK.md.
import { watch } from 'vue'

import { readComments } from '@open-pencil/scene-graph/comments'

import { makeFigmaFromStore } from '@/app/automation/bridge/figma-factory'
import { createAutomationEvalHandler } from '@/app/automation/bridge/eval-handler'
import { useCollabIdentity } from '@/app/collab/identity'
import { useComments } from '@/app/comments/use'
import { holdsUnkeptEdits } from '@/app/document/close/controller'
import { getActiveEditorStore, type EditorStore } from '@/app/editor/active-store'
import { toast } from '@/app/shell/ui'
import { openFileInNewTab } from '@/app/tabs'

import { keepMarks, onMarked } from './marks'

const CHANGED = 'This file changed on disk. Reload it.'

export async function openFromCowtree(): Promise<void> {
  const asked = new URLSearchParams(location.search)
  const ticket = asked.get('design')
  if (!ticket) return
  const person = useCollabIdentity()
  if (!person.hasChosenName.value) person.setName('You')
  const address = `/file/${encodeURIComponent(ticket)}`
  const answer = await fetch(address)
  if (!answer.ok) return void toast.error('Open the file again from the Design page of cowtree.')
  const name = decodeURIComponent(answer.headers.get('X-Cowtree-Name') ?? 'design.fig')
  let version = answer.headers.get('X-Cowtree-Version') ?? ''
  let file = new File([await answer.blob()], name)
  let saving = false

  const save = async (data: Blob) => {
    saving = true
    const sent = await fetch(address, { method: 'POST', headers: { 'X-Cowtree-Opened': version }, body: data }).catch(() => null)
    const said = (await sent?.json().catch(() => null) ?? {}) as { version?: string; error?: string }
    saving = false
    if (!sent?.ok || !said.version) {
      toast.error(said.error ?? 'The file was not saved.')
      throw new Error(said.error ?? 'The file was not saved.')
    }
    version = said.version
    file = new File([data], name)
  }

  const handle = {
    kind: 'file',
    name,
    getFile: async () => file,
    queryPermission: async () => 'granted',
    requestPermission: async () => 'granted',
    isSameEntry: async (other: unknown) => other === handle,
    createWritable: async () => {
      const parts: BlobPart[] = []
      return new WritableStream<Uint8Array<ArrayBuffer>>({
        write: (part) => void parts.push(part.slice()),
        close: () => save(new Blob(parts))
      })
    }
  } as unknown as FileSystemFileHandle

  await openFileInNewTab(file, { handle })
  const store = getActiveEditorStore()
  void listen(store, ticket, () => (saving ? null : version))
  await show(store, { thread: asked.get('thread'), node: asked.get('node') })
  addEventListener('message', (event) => {
    if (event.source !== parent) return
    const what = event.data?.cowtree
    const answer = (yes: boolean) => parent.postMessage({ cowtree: what, yes }, event.origin)
    if (what === 'show') void show(store, event.data)
    if (what === 'unsaved') answer(holdsUnkeptEdits(store))
    if (what === 'save') void store.saveFigFile().then(() => answer(!holdsUnkeptEdits(store)), () => answer(false))
  })
}

/** Goes to a comment, or to its screen when the thread is done or not in the file. */
export async function show(store: EditorStore, at: { thread?: unknown; node?: unknown }): Promise<void> {
  if (getActiveEditorStore() !== store) return
  const comments = useComments()
  const thread = comments.threads.value.find((entry) => entry.id === at.thread && !entry.deleted)
  if (thread && !thread.resolved) return comments.focusThread(thread.id)
  // A done comment has no pin on the canvas, so its screen is shown large.
  const node = store.graph.getNode(thread?.nodeId ?? (typeof at.node === 'string' ? at.node : ''))
  const page = node && store.graph.pageOf(node.id)
  if (!node || !page) return
  if (store.state.currentPageId !== page) await store.switchPage(page)
  store.select([node.id])
  store.zoomToSelection()
}

type Job = { id: string; code: string; read?: boolean }

/** Every comment and reply a person wrote, by id. */
function written(store: EditorStore) {
  return readComments(store.graph)
    .filter((thread) => !thread.deleted)
    .flatMap((thread) => [thread, ...thread.replies].map((said) => ({ said, thread })))
}

/**
 * Takes the commands of agents and runs them on the open document, and tells cowtree about new
 * comments. A long poll with no timer, so a hidden tab stays as fast as a visible one.
 */
async function listen(store: EditorStore, ticket: string, opened: () => string | null): Promise<void> {
  const at = (what: string) => `/${what}/${encodeURIComponent(ticket)}`
  const send = (what: string, data: unknown) =>
    fetch(at(what), { method: 'POST', body: JSON.stringify(data) }).catch(() => null)
  const run = createAutomationEvalHandler(makeFigmaFromStore)
  const known = new Set(written(store).map(({ said }) => said.id))
  let other = ''
  let clean = true
  let timer = 0
  let keeping: Promise<unknown> | null = null

  /** What the person says is saved a moment later, when the file had no other unsaved edits. */
  const keepSoon = () => {
    if (!clean && !timer && !keeping) return
    clearTimeout(timer)
    timer = window.setTimeout(() => void keepNow(), 1500)
  }
  const keepNow = async () => {
    clearTimeout(timer)
    const due = timer > 0
    timer = 0
    await keeping
    if (!due) return
    keeping = store.saveFigFile().catch(() => false)
    await keeping
    keeping = null
  }
  onMarked((changed) => {
    if (changed === store) keepSoon()
  })

  /** Sends what the person wrote. */
  const tell = async () => {
    let sent = false
    for (const { said, thread } of written(store)) {
      if (known.has(said.id)) continue
      known.add(said.id)
      // A script's comment names its agent and wakes nobody.
      if (said.agent) continue
      const node = thread.nodeId ? store.graph.getNode(thread.nodeId) : undefined
      const got = await send('comment', {
        text: said.text,
        thread: thread.id,
        page: thread.pageName,
        node: thread.nodeId ?? '',
        layer: node?.name ?? 'canvas',
        screen: node?.pluginData.find((entry) => entry.key === 'screen')?.value ?? ''
      })
      if (!got || got.status === 404 || got.status >= 500) known.delete(said.id)
      else sent = true
    }
    if (sent) keepSoon()
  }
  watch(useComments().threads, () => void tell())

  // The editor loads a page when it is opened; the counts and the marks need all of them.
  const loaded = (async () => {
    for (const page of store.graph.getPages()) await store.loadPageNodes(page.id).catch(() => {})
    store.requestRender()
  })()

  const work = async ({ id, code, read }: Job) => {
    await loaded
    await keepNow()
    const keep = !read && !holdsUnkeptEdits(store)
    try {
      const target = { store, pageId: store.state.currentPageId } as Parameters<typeof run>[0]
      const out = (await keepMarks(store, () => run(target, { code }))) as { result: unknown }
      if (keep) await store.saveFigFile()
      await send('live', { id, ok: true, saved: keep, result: JSON.parse(JSON.stringify(out.result ?? null)) })
    } catch (error) {
      await send('live', { id, ok: false, error: error instanceof Error ? error.message : String(error) })
    }
  }

  for (;;) {
    clean = !holdsUnkeptEdits(store)
    const got = await fetch(`${at('live')}?unsaved=${clean ? 0 : 1}`).then(
      (r) => (r.ok ? (r.json() as Promise<{ version: string; jobs: Job[] }>) : null),
      () => null
    )
    if (!got) {
      await new Promise((done) => setTimeout(done, 3000))
      continue
    }
    const mine = opened()
    if (mine && got.version !== mine) {
      // Twice the same, so a save of our own that crossed this answer is not taken for another's.
      if (other === got.version) toast.error(CHANGED)
      other = other === got.version ? 'told' : other === 'told' ? other : got.version
    } else other = ''
    await tell()
    for (const job of got.jobs) await work(job)
  }
}
