<script setup lang="ts">
// cowtree: marks the selected screen as OK or to change. See design/FORK.md.
import { tv } from 'tailwind-variants'
import { computed } from 'vue'

import { useMarks, type Mark } from '@/app/cowtree/marks'
import theme from '@/theme/figjam/toolbar'
import { floatingSurface } from '@/theme/overlay'

const { selected, mark } = useMarks()
const styles = tv(theme)()
const several = computed(() => selected.value.length > 1)
const name = computed(() => (several.value ? `${selected.value.length} screens` : selected.value[0]?.name))
const now = computed(() => {
  const all = new Set(selected.value.map((node) => node.status))
  return all.size === 1 ? [...all][0] : null
})
const press = (what: Mark) => mark(now.value === what ? null : what)
</script>

<template>
  <div
    v-if="selected.length"
    role="toolbar"
    aria-label="Your mark on this screen"
    data-test-id="screen-bar"
    :class="['absolute inset-x-0 bottom-16 z-10 mx-auto w-max', styles.bar(), floatingSurface]"
    @pointerdown.stop
  >
    <span class="max-w-48 shrink-0 truncate px-2 text-xs font-semibold text-surface">{{ name }}</span>
    <span v-if="now === 'again'" class="shrink-0 pe-1 text-xs text-muted">Changed, look again</span>
    <span :class="styles.divider()" />
    <button
      type="button"
      :aria-pressed="now === 'ok'"
      :class="[styles.trigger(), 'gap-1.5 text-xs whitespace-nowrap', now === 'ok' && 'bg-hover text-surface']"
      @click="press('ok')"
    >
      <icon-lucide-check class="size-4 text-[#14ae5c]" />
      {{ several ? 'These are OK' : 'This screen is OK' }}
    </button>
    <button
      type="button"
      :aria-pressed="now === 'change'"
      :class="[styles.trigger(), 'gap-1.5 text-xs whitespace-nowrap', now === 'change' && 'bg-hover text-surface']"
      @click="press('change')"
    >
      <icon-lucide-pencil class="size-4 text-[#e8590c]" />
      {{ several ? 'Change these' : 'Change this screen' }}
    </button>
  </div>
</template>
