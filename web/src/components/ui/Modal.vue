<script lang="ts">
import { shallowRef } from 'vue'

/** The dialog on screen: nothing outside it is seen or read out. */
export const onScreen = shallowRef<HTMLElement>()
</script>

<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, onUnmounted, ref, useId } from 'vue'
import { keepFocus } from '@/lib/focus'

const props = defineProps<{
  title: string
}>()

const emit = defineEmits<{
  close: []
}>()

const titleId = useId()
const dialog = ref<HTMLDialogElement>()

/** The menu it was picked from may be gone before this is drawn. */
const giveBack = keepFocus(true)

function onKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape') return
  // The page closes it, not the browser: it may have to stay.
  e.preventDefault()
  emit('close')
}

let pressedVeil = false

function onPress(e: PointerEvent) {
  pressedVeil = e.target === dialog.value
}

/** Text selected with the mouse may end on the veil: only a press that began there closes. */
function onVeil() {
  if (pressedVeil) emit('close')
}

/** The browser may close it whatever the page says, as a second Back does on a phone. */
async function onClosed() {
  emit('close')
  await nextTick()
  if (dialog.value && !dialog.value.open) open()
}

function open() {
  dialog.value?.showModal?.()
  // Not its first button, that the browser would choose.
  dialog.value?.focus?.({ preventScroll: true })
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown)
  open()
  onScreen.value = dialog.value
})

onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown)
  if (onScreen.value === dialog.value) onScreen.value = undefined
  // The page can have the focus again.
  dialog.value?.close?.()
})

onUnmounted(giveBack)
</script>

<template>
  <!-- The veil has its colour in full: some browsers give it none of the page's variables.
       The dialog has no margin of its own: a click on it is one on the veil, or on its edge.
       The room above it is always kept for a message: were it to move, so would its buttons. -->
  <dialog
    ref="dialog"
    role="dialog"
    aria-modal="true"
    :aria-labelledby="titleId"
    tabindex="-1"
    class="top-16 bottom-4 m-auto flex max-h-[calc(100%-5rem)] w-[calc(100%-2rem)] max-w-sm overflow-visible bg-transparent text-foreground outline-none backdrop:bg-[#0009]"
    @pointerdown="onPress"
    @click.self="onVeil"
    @cancel.self.prevent="emit('close')"
    @close.self="onClosed"
  >
    <div class="bg-card border border-border rounded-xl p-5 w-full flex flex-col gap-4">
      <h2 :id="titleId" class="text-lg font-bold text-foreground">{{ props.title }}</h2>
      <!-- The margin leaves room for the ring of what has the focus. -->
      <div class="-m-1 flex min-h-0 flex-col gap-4 overflow-y-auto p-1 empty:hidden">
        <slot />
      </div>
      <div class="flex justify-end gap-2">
        <slot name="footer" />
      </div>
    </div>
  </dialog>
</template>
