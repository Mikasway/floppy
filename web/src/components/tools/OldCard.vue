<script setup lang="ts">
import { ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { useBagTrip } from '@/composables/useBagTrip'
import { find } from '@/lib/oldCard/find'
import { pack } from '@/lib/oldCard/pack'
import OldCardDialog from '@/components/tools/OldCardDialog.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Progress from '@/components/ui/Progress.vue'
import { FolderOpen, Loader2 } from 'lucide-vue-next'

/** An old card, read by this computer: its saves and its lists make a moving bag for the console. */
const { t } = useI18n()
const titleId = useId()

const trip = useBagTrip('oldCard')
const { step, error, progress, dialog, busy, apply, close } = trip
const folderInput = ref<HTMLInputElement>()
/** A phone opens files, and may have no way to open a folder. */
const opensFolders = typeof HTMLInputElement !== 'undefined' && 'webkitdirectory' in HTMLInputElement.prototype

function pick() {
  if (!busy.value) folderInput.value?.click()
}

async function onPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const files = [...(input.files ?? [])]
  // The same card can be chosen again.
  input.value = ''
  if (files.length) await take(files)
}

async function take(files: File[]) {
  if (busy.value) return
  step.value = 'reading'
  error.value = ''
  let bag: File
  try {
    const byPath = new Map(files.map((file) => [file.webkitRelativePath, file]))
    const found = find([...byPath].map(([path, { size }]) => ({ path, size })))
    if (found.kind === 'none') {
      step.value = 'idle'
      error.value = t('tools.oldCard.none')
      return
    }
    bag = await pack(found, (path) => byPath.get(path)!.arrayBuffer())
  } catch {
    step.value = 'idle'
    error.value = t('tools.oldCard.unread')
    return
  }
  // The page was left while the card was read: nothing is sent behind the user's back.
  if (!trip.left()) await trip.send(bag, true)
}
</script>

<template>
  <Card role="region" :aria-labelledby="titleId" class="flex flex-col gap-4 p-5">
    <div class="space-y-1">
      <h2 :id="titleId" class="text-lg font-bold">{{ $t('tools.oldCard.title') }}</h2>
      <p class="max-w-prose text-pretty text-sm text-muted-foreground">{{ $t('tools.oldCard.note') }}</p>
    </div>
    <p v-if="!opensFolders" class="text-sm">{{ $t('tools.oldCard.noFolders') }}</p>
    <template v-else>
      <input ref="folderInput" type="file" webkitdirectory class="hidden" @change="onPicked" />
      <div class="flex flex-col min-[480px]:flex-row">
        <Button variant="outline" :aria-disabled="busy" :class="busy && 'opacity-50'" @click="pick">
          <FolderOpen class="h-4 w-4" />
          {{ $t('tools.oldCard.choose') }}
        </Button>
      </div>
      <p class="max-w-prose text-pretty text-sm text-muted-foreground">{{ $t('tools.oldCard.browserNote') }}</p>
    </template>

    <div v-if="step === 'sending'" class="space-y-2">
      <div class="flex items-center justify-between text-sm">
        <span class="font-medium text-foreground">{{ $t('tools.oldCard.name') }}</span>
        <span class="ml-2 shrink-0 font-mono text-foreground/60">{{ progress }}%</span>
      </div>
      <Progress
        :value="progress"
        role="progressbar"
        :aria-label="$t('tools.oldCard.sending')"
        :aria-valuenow="progress"
        aria-valuemin="0"
        aria-valuemax="100"
      />
    </div>
    <div v-if="step === 'reading' || step === 'checking'" role="status" class="flex items-start gap-3 text-sm">
      <Loader2 class="mt-0.5 h-4 w-4 shrink-0 animate-spin" />
      <span>{{ $t(step === 'reading' ? 'tools.oldCard.reading' : 'tools.oldCard.checking') }}</span>
    </div>
    <ErrorNote v-if="error">{{ error }}</ErrorNote>

    <OldCardDialog v-if="dialog" v-bind="dialog" @apply="apply" @close="close" />
  </Card>
</template>
