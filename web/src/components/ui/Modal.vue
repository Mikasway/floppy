<script setup lang="ts">
import { onMounted, onUnmounted, ref, useId } from 'vue'

const props = defineProps<{
  title: string
}>()

const emit = defineEmits<{
  close: []
}>()

const titleId = useId()
const dialog = ref<HTMLElement>()
/** What had the focus: it has it back, unless the page gave it to something else. */
let before: Element | null = null

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    emit('close')
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown)
  before = document.activeElement
  dialog.value?.focus?.({ preventScroll: true })
})

onUnmounted(() => {
  document.removeEventListener('keydown', onKeydown)
  if (document.activeElement === document.body && before instanceof HTMLElement) before.focus({ preventScroll: true })
})
</script>

<template>
  <div
    class="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
    @click.self="emit('close')"
  >
    <div
      ref="dialog"
      role="dialog"
      aria-modal="true"
      :aria-labelledby="titleId"
      tabindex="-1"
      class="bg-card border border-border rounded-xl p-5 w-full max-w-sm max-h-full flex flex-col gap-4 outline-none"
    >
      <h2 :id="titleId" class="text-lg font-bold text-foreground">{{ props.title }}</h2>
      <!-- The margin leaves room for the ring of what has the focus. -->
      <div class="-m-1 flex min-h-0 flex-col gap-4 overflow-y-auto p-1 empty:hidden">
        <slot />
      </div>
      <div class="flex justify-end gap-2">
        <slot name="footer" />
      </div>
    </div>
  </div>
</template>
