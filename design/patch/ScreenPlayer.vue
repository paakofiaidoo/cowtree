<script setup lang="ts">
// cowtree: Play shows one screen as the app shows it, and a tap on a linked part goes on. See design/FORK.md.
import { useEventListener } from '@vueuse/core'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'

import { useMarks } from '@/app/cowtree/marks'
import { linksOf, partsOf, placeOf, screenBy, viewOf, widthOf, type Part } from '@/app/cowtree/play'
import { useEditorStore } from '@/app/editor/active-store'
import AppButton from '@/components/ui/button/AppButton.vue'
import IconButton from '@/components/ui/button/IconButton.vue'

const store = useEditorStore()
const { screens, selected, now, mark, say } = useMarks()

const id = ref('')
const past = ref<string[]>([])
const pictures = shallowRef<{ of: string; parts: { url: string; at: Part['at'] }[] }>({ of: '', parts: [] })
const failed = ref(false)
const hint = ref(false)
const asking = ref(false)
const text = ref('')
const body = ref<HTMLElement>()

const playing = computed(() => store.state.canvasView.id === 'play' && screens.value.size > 0)
const order = computed(() => [...screens.value.keys()])
const screen = computed(() => {
  void store.state.sceneVersion
  return playing.value && id.value ? store.graph.getNode(id.value) : undefined
})
const view = computed(() => screen.value && viewOf(store.graph, screen.value))
const links = computed(() => (screen.value ? linksOf(store.graph, screen.value, screens.value.keys()) : []))
const spots = computed(() => links.value.filter((link) => link.at))
/** Each screen once, by name, also those with no place to tap. */
const named = computed(() => [...new Map(links.value.map((link) => [link.to.id, link.to])).values()])
const wide = computed(() => !!view.value && widthOf(view.value) > 500)
/** The window of the app: a long screen scrolls inside the height of a phone, a wide page inside a browser window. */
const frame = computed(() => {
  if (!view.value) return {}
  const width = widthOf(view.value)
  const height = (view.value.height * width) / view.value.width
  const shown = Math.min(height, wide.value ? width * 0.625 : 844)
  return { height: `${shown}px`, aspectRatio: `${width} / ${shown}` }
})
const at = computed(() => order.value.indexOf(id.value))

async function go(to: string, back = false) {
  const page = store.graph.pageOf(to)
  if (!page) return
  if (!back && id.value) past.value.push(id.value)
  asking.value = false
  text.value = ''
  id.value = to
  if (store.state.currentPageId !== page) await store.switchPage(page)
  if (id.value !== to) return
  store.select([to])
  body.value?.scrollTo(0, 0)
}
function goBack() {
  const last = past.value.pop()
  if (last) void go(last, true)
}
function step(by: number) {
  const next = order.value[at.value + by]
  if (next) void go(next)
}
function close() {
  store.stopPlay()
  if (selected.value.length) store.zoomToSelection()
}
function tap() {
  hint.value = true
  setTimeout(() => (hint.value = false), 900)
}
function sendChange() {
  const words = text.value.trim()
  if (!words) return
  if (now.value !== 'change') mark('change')
  say(words)
  asking.value = false
  text.value = ''
}

watch(
  playing,
  (on) => {
    if (!on) return void (id.value = '')
    past.value = []
    void go(selected.value[0]?.id ?? screenBy(store.graph, order.value, store.state.currentPageId) ?? order.value[0])
  },
  { immediate: true }
)

const drop = () => {
  for (const part of pictures.value.parts) URL.revokeObjectURL(part.url)
  pictures.value = { of: '', parts: [] }
}
onScopeDispose(drop)
watch(
  () => view.value?.id,
  async (of) => {
    failed.value = false
    drop()
    if (!of || !view.value) return
    for (const { id: layer, scale, at: place } of partsOf(store.graph, view.value)) {
      const data = await store.renderExportImage([layer], scale, 'PNG', store.graph.pageOf(of) ?? undefined).catch(() => null)
      if (view.value?.id !== of) return
      if (!data) {
        failed.value = !pictures.value.parts.length
        return
      }
      const url = URL.createObjectURL(new Blob([data], { type: 'image/png' }))
      pictures.value = { of, parts: [...pictures.value.parts, { url, at: place }] }
    }
  },
  { immediate: true }
)

useEventListener(
  window,
  'keydown',
  (event) => {
    if (!playing.value) return
    const writing = event.target instanceof HTMLTextAreaElement
    if (event.key === 'Escape') {
      if (asking.value) asking.value = false
      else close()
    } else if (writing) return
    else if (event.key === 'ArrowRight') step(1)
    else if (event.key === 'ArrowLeft') step(-1)
    else if (event.key === 'Backspace') goBack()
    else return
    event.preventDefault()
    event.stopImmediatePropagation()
  },
  { capture: true }
)
</script>

<template>
  <Teleport to="body">
    <div
      v-if="playing && screen && view"
      role="dialog"
      aria-modal="true"
      :aria-label="`Play: ${screen.name}`"
      data-test-id="screen-player"
      class="fixed inset-0 z-50 flex flex-col bg-panel text-surface"
    >
      <header class="flex shrink-0 items-center gap-2 border-b border-border px-3 py-2">
        <AppButton :disabled="!past.length" @click="goBack">
          <icon-lucide-arrow-left class="size-3.5" />
          Back
        </AppButton>
        <span class="min-w-0 flex-1 truncate text-center text-sm font-semibold">{{ screen.name }}</span>
        <AppButton data-test-id="screen-player-close" @click="close">
          <icon-lucide-x class="size-3.5" />
          Close
        </AppButton>
      </header>
      <div class="flex min-h-0 flex-1 justify-center gap-6 p-4 max-md:flex-col max-md:items-center max-md:gap-3 max-md:p-2">
        <div
          ref="body"
          class="max-h-full max-w-full min-h-0 self-center overflow-y-auto"
          :class="wide ? 'rounded-lg' : 'rounded-[2.25rem]'"
          :style="frame"
        >
          <div class="relative w-full" :style="{ aspectRatio: `${view.width} / ${view.height}` }" @click="tap">
            <template v-if="pictures.of === view.id">
              <img
                v-for="(part, index) in pictures.parts"
                :key="part.url"
                :src="part.url"
                :alt="index ? '' : screen.name"
                class="absolute"
                :style="placeOf(part.at)"
                draggable="false"
              />
            </template>
            <p v-else class="p-6 text-center text-xs text-muted">{{ failed ? 'This screen could not be drawn.' : 'Opening the screen' }}</p>
            <button
              v-for="(link, index) in spots"
              :key="index"
              type="button"
              :aria-label="`Go to ${link.to.name}`"
              :class="['absolute cursor-pointer rounded-md hover:bg-accent/15', hint && 'bg-accent/30']"
              :style="placeOf(link.at!)"
              @click.stop="go(link.to.id)"
            />
          </div>
        </div>
        <aside
          class="flex w-56 shrink-0 flex-col gap-1 self-center overflow-y-auto max-md:max-h-24 max-md:w-full"
          :class="spots.length && 'max-md:hidden'"
        >
          <h2 class="px-2 text-xs font-semibold">{{ named.length ? 'Goes to' : 'No links on this screen yet' }}</h2>
          <button
            v-for="to in named"
            :key="to.id"
            type="button"
            class="rounded-md px-2 py-1.5 text-start text-xs text-muted hover:bg-hover hover:text-surface"
            @click="go(to.id)"
          >
            {{ to.name }}
          </button>
        </aside>
      </div>
      <!-- No form: the frame of cowtree does not let a form send. -->
      <div v-if="asking" data-test-id="screen-player-ask" class="mx-auto flex w-full max-w-lg shrink-0 items-end gap-2 px-3 pb-2">
        <textarea
          v-model="text"
          rows="2"
          aria-label="What must change?"
          placeholder="What must change?"
          class="min-w-0 flex-1 resize-none rounded-md border border-border bg-input px-2 py-1.5 text-sm text-surface outline-none focus:border-accent"
          @vue:mounted="({ el }: { el: HTMLElement }) => el.focus()"
          @keydown.enter.exact.prevent="sendChange"
        />
        <AppButton variant="soft" :disabled="!text.trim()" @click="sendChange">Send</AppButton>
      </div>
      <footer class="flex shrink-0 flex-wrap items-center justify-center gap-2 border-t border-border px-3 py-2">
        <IconButton label="The screen before this one" :disabled="at < 1" @click="step(-1)">
          <icon-lucide-chevron-left class="size-4" />
        </IconButton>
        <span class="text-xs text-muted tabular-nums">{{ at + 1 }} of {{ order.length }}</span>
        <IconButton label="The next screen" :disabled="at >= order.length - 1" @click="step(1)">
          <icon-lucide-chevron-right class="size-4" />
        </IconButton>
        <AppButton :aria-pressed="now === 'ok'" :variant="now === 'ok' ? 'soft' : 'ghost'" @click="mark(now === 'ok' ? null : 'ok')">
          <icon-lucide-check class="size-4 text-[#14ae5c]" />
          This screen is OK
        </AppButton>
        <AppButton :aria-pressed="now === 'change'" :variant="now === 'change' ? 'soft' : 'ghost'" @click="asking = !asking">
          <icon-lucide-pencil class="size-4 text-[#e8590c]" />
          Change this screen
        </AppButton>
      </footer>
    </div>
  </Teleport>
</template>
