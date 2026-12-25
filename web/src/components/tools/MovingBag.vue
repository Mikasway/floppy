<script lang="ts">
/** Counts the bags sent since the page was loaded, whichever block sent them. */
let sends = 0
</script>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { applyBag, BagError, downloadBag, dropBag, sendBag, type BagChanges, type BagPreview } from '@/api/bag'
import { refusalOf } from '@/api/client'
import { bagErrorText, bagStopTitle, type BagStep } from '@/lib/bag'
import { toast } from '@/lib/toast'
import BagDialog from '@/components/tools/BagDialog.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Progress from '@/components/ui/Progress.vue'
import { Check, Download, Loader2, Upload } from 'lucide-vue-next'

/** The moving bag: the player's saves, lists and settings, out of this card or into it. */
const { t } = useI18n()
const titleId = useId()

const step = ref<'idle' | 'packing' | 'packed' | 'sending' | 'checking' | 'preview' | 'applying' | 'done' | 'stopped'>('idle')
const error = ref('')
const packed = ref({ name: '', skipped: 0 })
const sentName = ref('')
const progress = ref(0)
const preview = ref<BagPreview>()
const done = ref<BagChanges>()
const stop = ref<BagError | null>(null)
const fileInput = ref<HTMLInputElement>()

const dialog = computed(() => {
  const at = step.value
  const changes = done.value ?? preview.value
  if (!changes) return null
  return at === 'preview' || at === 'applying' || at === 'done' || at === 'stopped' ? { step: at, changes, stop: stop.value } : null
})
// The bag of an open dialog is not over: another one would take its place.
const busy = computed(() => !!dialog.value || ['packing', 'sending', 'checking'].includes(step.value))

let sending: AbortController | undefined
let away = false

function failed(e: unknown, what: BagStep) {
  step.value = 'idle'
  // The PIN was refused: the login page says so.
  if (refusalOf(e)) return
  error.value = bagErrorText(e, what)
  // Another page is on screen: a note here would not be seen. A send was stopped by leaving.
  if (away && what !== 'send') toast(error.value)
}

async function pack() {
  if (busy.value) return
  step.value = 'packing'
  error.value = ''
  try {
    packed.value = await downloadBag()
    step.value = 'packed'
  } catch (e) {
    failed(e, 'pack')
  }
}

function pick() {
  if (!busy.value) fileInput.value?.click()
}

async function onPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  // The same file can be chosen again.
  input.value = ''
  if (file) await send(file)
}

async function send(file: File) {
  if (busy.value) return
  step.value = 'sending'
  error.value = ''
  sentName.value = file.name
  progress.value = 0
  preview.value = undefined
  done.value = undefined
  stop.value = null
  sending = new AbortController()
  const mine = ++sends
  try {
    const seen = await sendBag(file, (pct) => {
      progress.value = pct
      if (pct >= 100) step.value = 'checking'
    }, sending.signal)
    if (away) {
      // Back on the page, the user may have sent the same bag again: the console knows both by one id.
      if (mine === sends) dropBag(seen.id)
      return
    }
    preview.value = seen
    step.value = 'preview'
  } catch (e) {
    failed(e, 'send')
  }
}

async function apply() {
  if (step.value !== 'preview' || !preview.value) return
  step.value = 'applying'
  try {
    done.value = await applyBag(preview.value.id)
    step.value = 'done'
    if (away) toast(t('tools.bag.doneTitle'))
  } catch (e) {
    if (!(e instanceof BagError) || !e.stopped) {
      // Refused before the first file: the bag would keep its room on the card.
      if (e instanceof BagError && e.code !== 'lost') dropBag(preview.value.id)
      return failed(e, 'apply')
    }
    stop.value = e
    step.value = 'stopped'
    if (away) toast(bagStopTitle(e))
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
</script>

<template>
  <Card role="region" :aria-labelledby="titleId" class="flex flex-col gap-4 p-5">
    <div class="space-y-1">
      <h2 :id="titleId" class="text-lg font-bold">{{ $t('tools.bag.title') }}</h2>
      <p class="max-w-prose text-pretty text-sm text-muted-foreground">{{ $t('tools.bag.note') }}</p>
    </div>
    <input ref="fileInput" type="file" accept=".zip,application/zip" class="hidden" @change="onPicked" />
    <div class="flex flex-col gap-3 min-[480px]:flex-row min-[480px]:flex-wrap">
      <Button :aria-disabled="busy" :class="busy && 'opacity-50'" @click="pack">
        <Loader2 v-if="step === 'packing'" class="h-4 w-4 animate-spin" />
        <Download v-else class="h-4 w-4" />
        {{ $t('tools.bag.pack') }}
      </Button>
      <Button variant="outline" :aria-disabled="busy" :class="busy && 'opacity-50'" @click="pick">
        <Upload class="h-4 w-4" />
        {{ $t('tools.bag.unpack') }}
      </Button>
    </div>

    <div v-if="step === 'sending'" class="space-y-2">
      <div class="flex items-center justify-between text-sm">
        <span class="truncate font-medium text-foreground">{{ sentName }}</span>
        <span class="ml-2 shrink-0 font-mono text-foreground/60">{{ progress }}%</span>
      </div>
      <Progress
        :value="progress"
        role="progressbar"
        :aria-label="$t('tools.bag.sending')"
        :aria-valuenow="progress"
        aria-valuemin="0"
        aria-valuemax="100"
      />
    </div>
    <div v-if="step === 'packing' || step === 'checking'" role="status" class="flex items-start gap-3 text-sm">
      <Loader2 class="mt-0.5 h-4 w-4 shrink-0 animate-spin" />
      <span>{{ $t(step === 'packing' ? 'tools.bag.packing' : 'tools.bag.checking') }}</span>
    </div>
    <div v-if="step === 'packed'" role="status" class="flex items-start gap-3 text-sm">
      <Check class="mt-0.5 h-4 w-4 shrink-0" />
      <div class="min-w-0 space-y-1">
        <i18n-t keypath="tools.bag.packed" tag="p">
          <!-- Whole on a line of its own rather than cut at a hyphen. -->
          <template #name><span class="inline-block max-w-full break-words">{{ packed.name }}</span></template>
        </i18n-t>
        <p v-if="packed.skipped" class="text-warn">{{ $t('tools.bag.packedWithout', packed.skipped) }}</p>
      </div>
    </div>
    <ErrorNote v-if="error">{{ error }}</ErrorNote>

    <BagDialog v-if="dialog" v-bind="dialog" @apply="apply" @close="close" />
  </Card>
</template>
