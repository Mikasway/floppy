import { computed, onBeforeUnmount, ref, shallowReactive, watchEffect } from 'vue'
import { applyBag, BagError, dropBag, sendBag, type BagChanges, type BagPreview } from '@/api/bag'
import { refusalOf } from '@/api/client'
import { i18n } from '@/i18n'
import { bagErrorText, bagStopTitle, bagWords, type BagStep, type BagWords } from '@/lib/bag'
import { toast } from '@/lib/toast'

/** Counts the bags sent since the page was loaded, whichever block sent them. */
let sends = 0
/** The blocks with something under way: the console holds one bag, another would take its place. */
const working = shallowReactive(new Set<object>())

/** Takes the turn of a block for as long as `mine` is true, and tells when it is another's. */
export function useTurn(mine: () => boolean) {
  const me = {}
  watchEffect(() => { if (mine()) working.add(me); else working.delete(me) }, { flush: 'sync' })
  onBeforeUnmount(() => working.delete(me))
  return computed(() => [...working].some((block) => block !== me))
}

/** The way of a bag to the console: sent, looked at, then unpacked or thrown away. `words` are those of the block. */
export function useBagTrip(words: BagWords) {
  const step = ref<'idle' | 'packing' | 'packed' | 'reading' | 'sending' | 'checking' | 'preview' | 'applying' | 'done' | 'stopped'>('idle')
  const error = ref('')
  const progress = ref(0)
  const preview = ref<BagPreview>()
  const done = ref<BagChanges>()
  const stop = ref<BagError | null>(null)
  let sending: AbortController | undefined
  let away = false

  const dialog = computed(() => {
    const at = step.value
    const changes = done.value ?? preview.value
    if (!changes) return null
    return at === 'preview' || at === 'applying' || at === 'done' || at === 'stopped' ? { step: at, changes, stop: stop.value } : null
  })
  // The bag of an open dialog is not over: another one would take its place.
  const mine = computed(() => !!dialog.value || ['packing', 'reading', 'sending', 'checking'].includes(step.value))
  const others = useTurn(() => mine.value)
  const busy = computed(() => mine.value || others.value)

  function failed(e: unknown, what: BagStep) {
    step.value = 'idle'
    // The PIN was refused: the login page says so.
    if (refusalOf(e)) return
    error.value = bagErrorText(e, what, words)
    // Another page is on screen: a note here would not be seen. A send was stopped by leaving.
    if (away && what !== 'send') toast(error.value)
  }

  /** `keep` when the saves of the card may stay: room is asked for the others alone. */
  async function send(file: File, keep = false) {
    step.value = 'sending'
    error.value = ''
    progress.value = 0
    preview.value = undefined
    done.value = undefined
    stop.value = null
    sending = new AbortController()
    const turn = ++sends
    try {
      const seen = await sendBag(file, (pct) => {
        progress.value = pct
        if (pct >= 100) step.value = 'checking'
      }, sending.signal, keep)
      if (away) {
        // Back on the page, the user may have sent the same bag again: the console knows both by one id.
        if (turn === sends) dropBag(seen.id)
        return
      }
      preview.value = seen
      step.value = 'preview'
    } catch (e) {
      failed(e, 'send')
    }
  }

  async function apply(keep = false) {
    if (step.value !== 'preview' || !preview.value) return
    step.value = 'applying'
    try {
      done.value = await applyBag(preview.value.id, keep)
      step.value = 'done'
      if (away) toast(i18n.global.t(bagWords(words, 'doneTitle')))
    } catch (e) {
      if (!(e instanceof BagError) || !e.stopped) {
        // Refused before the first file: the bag would keep its room on the card.
        if (e instanceof BagError && e.code !== 'lost') dropBag(preview.value.id)
        return failed(e, 'apply')
      }
      stop.value = e
      step.value = 'stopped'
      if (away) toast(bagStopTitle(e, words))
    }
  }

  function close() {
    if (step.value === 'preview' && preview.value) dropBag(preview.value.id)
    step.value = 'idle'
  }

  onBeforeUnmount(() => {
    away = true
    // Sent whole, it already waits on the console: its answer says which bag to throw away.
    if (step.value === 'sending') sending?.abort()
    if (step.value === 'preview' && preview.value) dropBag(preview.value.id)
  })

  return { step, error, progress, dialog, busy, failed, send, apply, close, left: () => away }
}
