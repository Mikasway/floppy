<script setup lang="ts">
import { ref, useId } from 'vue'
import { downloadBag } from '@/api/bag'
import { useBagTrip } from '@/composables/useBagTrip'
import BagDialog from '@/components/tools/BagDialog.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Progress from '@/components/ui/Progress.vue'
import { Check, Download, Loader2, Upload } from 'lucide-vue-next'

/** The moving bag: the player's saves, lists and settings, out of this card or into it. */
const titleId = useId()

const trip = useBagTrip('bag')
const { step, error, progress, dialog, busy, failed, apply, close } = trip
const packed = ref({ name: '', skipped: 0 })
const sentName = ref('')
const fileInput = ref<HTMLInputElement>()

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
  sentName.value = file.name
  await trip.send(file)
}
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

    <BagDialog v-if="dialog" v-bind="dialog" @apply="apply()" @close="close" />
  </Card>
</template>
