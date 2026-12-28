<script setup lang="ts">
// cowtree: how many screens of a page or section are marked. See design/FORK.md.
import { computed } from 'vue'

import { useMarks } from '@/app/cowtree/marks'

const { id } = defineProps<{ id: string }>()
const { counts } = useMarks()
const sum = computed(() => counts.value.get(id))
const label = computed(() => {
  const s = sum.value
  if (!s) return ''
  const parts = [s.ok && `${s.ok} OK`, s.change && `${s.change} to change`, s.again && `${s.again} to look at again`]
  return [...parts.filter(Boolean), `${s.all} screens`].join(', ')
})
</script>

<template>
  <span
    v-if="sum"
    role="img"
    :aria-label="label"
    :title="label"
    data-test-id="mark-counts"
    class="flex shrink-0 items-center gap-1.5 text-2xs text-muted tabular-nums"
  >
    <span v-if="sum.again" class="flex items-center gap-0.5"><icon-lucide-eye class="size-3 text-[#0d99ff]" />{{ sum.again }}</span>
    <span v-if="sum.change" class="flex items-center gap-0.5"><icon-lucide-pencil class="size-3 text-[#e8590c]" />{{ sum.change }}</span>
    <span class="flex items-center gap-0.5"><icon-lucide-check v-if="sum.ok" class="size-3 text-[#14ae5c]" />{{ sum.ok ? `${sum.ok}/${sum.all}` : sum.all }}</span>
  </span>
</template>
