<script setup lang="ts">
// cowtree: the marks and all comments of the selected screen, or of the page, under the properties. See design/FORK.md.
import { useLocalStorage } from '@vueuse/core'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'

import type { CommentThread } from '@open-pencil/scene-graph'
import { liveReplies } from '@open-pencil/scene-graph/comments'

import { useComments } from '@/app/comments/use'
import { show } from '@/app/cowtree/design'
import { useMarks } from '@/app/cowtree/marks'
import { useEditorStore } from '@/app/editor/active-store'
import CommentComposer from '@/components/comments/CommentComposer.vue'
import CommentMessage from '@/components/comments/CommentMessage.vue'
import { comments as commentsTheme } from '@/components/comments/ui'
import IconButton from '@/components/ui/button/IconButton.vue'
import PanelHeader from '@/components/ui/panel/PanelHeader.vue'

import MarkButtons from './MarkButtons.vue'

const store = useEditorStore()
const comments = useComments()
const { selected, name, now, screenOf, pageId, say } = useMarks()
const ui = commentsTheme()
const open = useLocalStorage('cowtree-history-open', true)
const text = ref('')
const list = useTemplateRef<HTMLElement>('list')

/** Every message in the order it was said, like a chat. */
const said = computed(() => {
  const ids = new Set(selected.value.map((node) => node.id))
  const place = (thread: CommentThread) => screenOf(thread.nodeId)
  return comments.threads.value
    .filter((thread) => !thread.deleted && (ids.size ? ids.has(place(thread)?.id ?? '') : thread.pageId === pageId.value))
    .flatMap((thread) =>
      [thread, ...liveReplies(thread)].map((entry) => ({ entry, thread, where: ids.size === 1 ? '' : place(thread)?.name }))
    )
    .sort((a, b) => a.entry.createdAt.localeCompare(b.entry.createdAt))
})

watch(
  [() => said.value.at(-1)?.entry.id, () => selected.value[0]?.id, open],
  () => void nextTick(() => list.value?.scrollTo({ top: list.value.scrollHeight })),
  { immediate: true }
)
watch(
  () => selected.value[0]?.id,
  () => (text.value = '')
)

function send(words: string) {
  say(words)
  text.value = ''
}
</script>

<template>
  <section
    aria-label="Comment history"
    data-test-id="screen-history"
    class="flex max-h-[45%] shrink-0 flex-col border-t border-border"
  >
    <PanelHeader>
      <template #icon><icon-lucide-messages-square class="size-3.5" /></template>
      {{ selected.length ? name : 'Comments on this page' }}
      <template #actions>
        <span class="text-2xs text-muted tabular-nums" :aria-label="`${said.length} messages`">{{ said.length }}</span>
        <IconButton :label="open ? 'Hide comments' : 'Show comments'" :aria-expanded="open" @click="open = !open">
          <icon-lucide-chevron-down v-if="open" class="size-3.5" />
          <icon-lucide-chevron-up v-else class="size-3.5" />
        </IconButton>
      </template>
    </PanelHeader>
    <template v-if="open">
      <div v-if="selected.length" class="flex shrink-0 items-center gap-1 px-2 pb-1">
        <MarkButtons short />
        <span v-if="now === 'again'" class="truncate text-xs text-muted">Changed, look again</span>
      </div>
      <p v-if="!said.length" class="px-3 pb-3 text-xs text-muted">No comments yet.</p>
      <div v-else ref="list" :class="ui.thread()">
        <div v-for="{ entry, thread, where } in said" :key="entry.id">
          <CommentMessage :author="entry.author" :color="entry.authorColor" :at="entry.createdAt" :text="entry.text">
            <template #actions>
              <IconButton label="Show on the canvas" @click="show(store, { thread: thread.id })">
                <icon-lucide-locate class="size-3" />
              </IconButton>
            </template>
          </CommentMessage>
          <p v-if="entry.id === thread.id && (where || thread.resolved)" class="ps-8 text-2xs text-muted">
            {{ [where, thread.resolved && 'Done'].filter(Boolean).join(' · ') }}
          </p>
        </div>
      </div>
      <div v-if="selected.length === 1" :class="ui.composerSlot()">
        <CommentComposer
          :key="selected[0].id"
          v-model="text"
          :picked="[]"
          label="Comment on this screen"
          @submit="send"
          @cancel="text = ''"
        />
      </div>
    </template>
  </section>
</template>
