<script lang="ts">
import { shallowRef } from 'vue'

/** The dialog on screen: nothing outside it is seen or read out. */
export const onScreen = shallowRef<HTMLElement>()
</script>

<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, onUnmounted, ref, useId } from 'vue'

const props = defineProps<{
  title: string
}>()

const emit = defineEmits<{
  close: []
}>()

const titleId = useId()
const dialog = ref<HTMLDialogElement>()

/** What had the focus, then what it was in: the menu it was picked from may be gone before this is drawn. */
const opener: Element[] = []
for (let at = document.activeElement; at; at = at.parentElement) opener.push(at)

const lost = () => !document.activeElement || document.activeElement === document.body

/** Gives the focus back to what opened this, to the one button of its menu, or to the place it was in. */
function giveBack() {
  // Nothing had it: the page itself did.
  if (opener[0] === document.body) return
  const place = opener.find((el) => el.isConnected)
  if (!(place instanceof HTMLElement)) return
  const buttons = place.querySelectorAll<HTMLElement>('button, a[href]')
  const near = buttons.length === 1 ? buttons[0]! : place
  near.focus({ preventScroll: true })
  if (!lost()) return
  // Not another button: the Enter that closed this may still be down, and would press it.
  place.tabIndex = -1
  place.style.outline = 'none'
  place.addEventListener('blur', () => {
    place.removeAttribute('tabindex')
    place.style.outline = ''
  }, { once: true })
  place.focus({ preventScroll: true })
}

function onKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape') return
  // The page closes it, not the browser: it may have to stay.
  e.preventDefault()
  emit('close')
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

onUnmounted(() => {
  // Unless the page gave it to something else.
  if (lost()) giveBack()
})
</script>

<template>
  <!-- The veil has its colour in full: some browsers give it none of the page's variables.
       The dialog has no margin of its own: a click on it is one on the veil, or on its edge. -->
  <dialog
    ref="dialog"
    role="dialog"
    aria-modal="true"
    :aria-labelledby="titleId"
    tabindex="-1"
    class="m-auto flex max-h-[calc(100%-2rem)] w-[calc(100%-2rem)] max-w-sm overflow-visible bg-transparent text-foreground outline-none backdrop:bg-[#0009]"
    @click.self="emit('close')"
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
