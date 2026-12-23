<script setup lang="ts">
import { computed, nextTick, onActivated, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { giveBackCopy, listGameCopies, StaleListError, type GameCopy, type GameRef } from '@/api/client'
import { confirm } from '@/lib/confirm'
import { copyDate, copyDetails } from '@/lib/copies'
import { toast } from '@/lib/toast'
import { uploadErrorText } from '@/lib/uploadError'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import ReadError from '@/components/ui/ReadError.vue'
import { History } from 'lucide-vue-next'

/** The copies the console kept of a game's saves, or of its states, each with a button to give it back. */
const props = defineProps<{ game: GameRef; kind: GameCopy['kind'] }>()
const emit = defineEmits<{ givenBack: [] }>()
const { t } = useI18n()

/** Enough for the last mistake: the older ones are one press away. */
const FIRST = 5

const copies = ref<GameCopy[]>([])
const complete = ref(true)
const loadError = ref('')
const error = ref('')
const errorNote = ref<InstanceType<typeof ErrorNote>>()
const busy = ref(false)
const all = ref(false)

const several = computed(() => new Set(copies.value.map((c) => c.file)).size > 1)
const listed = computed(() => (all.value ? copies.value : copies.value.slice(0, FIRST)))

let lastLoad = 0

async function load() {
  const mine = ++lastLoad
  try {
    const found = await listGameCopies(props.game)
    if (mine !== lastLoad) return
    copies.value = found.copies.filter((c) => c.kind === props.kind)
    complete.value = found.complete
    loadError.value = ''
  } catch (e) {
    if (mine === lastLoad) loadError.value = uploadErrorText(e, t('copies.loadFailed'))
  }
}

function said({ changed, resumeCores }: Awaited<ReturnType<typeof giveBackCopy>>): string {
  if (!changed) return t('copies.same')
  if (props.kind === 'state') return t('copies.doneState')
  return resumeCores.length ? t('copies.doneSaveResume') : t('copies.doneSave')
}

async function giveBack(copy: GameCopy) {
  if (busy.value) return
  const game = props.game
  const ok = await confirm({
    title: t('copies.confirmTitle', { date: copyDate(copy) }),
    body: props.kind === 'state' ? t('copies.confirmState') : t('copies.confirmSave'),
    confirmLabel: t('copies.confirm'),
  })
  if (!ok) return
  busy.value = true
  error.value = ''
  try {
    toast(said(await giveBackCopy(game, copy.id)))
    emit('givenBack')
  } catch (e) {
    // The page has left for the list, which says why.
    if (e instanceof StaleListError) return
    error.value = uploadErrorText(e, t('copies.failed'))
  } finally {
    busy.value = false
  }
  // What was replaced is a copy too now, and one that is gone leaves the list.
  await load()
  // The button may be far below the note.
  await nextTick()
  errorNote.value?.$el.scrollIntoView({ block: 'nearest' })
}

defineExpose({ load })
onMounted(load)
// Something given back in the other tab makes copies here.
let opened = false
onActivated(() => {
  if (opened) load()
  opened = true
})
</script>

<template>
  <section v-if="copies.length || loadError || !complete || error" class="space-y-2 pt-4">
    <h2 class="text-sm font-semibold uppercase tracking-wider text-foreground/60">{{ $t('copies.title') }}</h2>
    <ErrorNote v-if="error" ref="errorNote" class="scroll-mt-28">{{ error }}</ErrorNote>
    <ReadError v-if="loadError" :retry="load">{{ loadError }}</ReadError>
    <p v-if="!complete" class="text-sm text-foreground/75">{{ $t('copies.incomplete') }}</p>
    <div
      v-for="copy in listed"
      :key="copy.id"
      class="flex flex-wrap sm:flex-nowrap items-center gap-3 px-4 py-3 rounded-lg border border-border bg-card"
    >
      <div class="flex items-center justify-center h-9 w-9 rounded-lg bg-accent/15 shrink-0">
        <History class="h-4 w-4 text-accent" />
      </div>
      <div class="flex-1 min-w-0">
        <div class="text-base font-semibold text-foreground">{{ copyDate(copy) }}</div>
        <div class="text-sm text-foreground/60 break-words">{{ copyDetails(copy, several) }}</div>
      </div>
      <Button
        variant="outline"
        size="sm"
        class="shrink-0 max-sm:w-full"
        :disabled="busy"
        :aria-label="$t('copies.giveBackDated', { date: copyDate(copy) })"
        @click="giveBack(copy)"
      >
        {{ $t('copies.giveBack') }}
      </Button>
    </div>
    <Button v-if="listed.length < copies.length" variant="ghost" size="sm" @click="all = true">
      {{ $t('copies.more', copies.length - listed.length) }}
    </Button>
  </section>
</template>
