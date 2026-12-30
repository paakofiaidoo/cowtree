<script setup lang="ts">
// cowtree: the person's two answers about the selected screens. See design/FORK.md.
import { tv } from 'tailwind-variants'
import { computed } from 'vue'

import { useMarks, type Mark } from '@/app/cowtree/marks'
import theme from '@/theme/figjam/toolbar'

const { short = false } = defineProps<{ short?: boolean }>()
const { selected, now, mark } = useMarks()
const styles = tv(theme)()
const many = computed(() => selected.value.length > 1)
const answers = computed<{ is: Mark; full: string; brief: string }[]>(() => [
  { is: 'ok', full: many.value ? 'These are OK' : 'This screen is OK', brief: 'OK' },
  { is: 'change', full: many.value ? 'Change these' : 'Change this screen', brief: 'Change' }
])
</script>

<template>
  <button
    v-for="answer in answers"
    :key="answer.is"
    type="button"
    :aria-label="answer.full"
    :aria-pressed="now === answer.is"
    :class="[styles.trigger(), 'gap-1.5 text-xs whitespace-nowrap', now === answer.is && 'bg-hover text-surface']"
    @click="mark(now === answer.is ? null : answer.is)"
  >
    <icon-lucide-check v-if="answer.is === 'ok'" class="size-4 text-[#14ae5c]" />
    <icon-lucide-pencil v-else class="size-4 text-[#e8590c]" />
    {{ short ? answer.brief : answer.full }}
  </button>
</template>
