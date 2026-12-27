<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Halt, Tally } from '@/lib/library/send'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Modal from '@/components/ui/Modal.vue'
import Progress from '@/components/ui/Progress.vue'
import { Check, Loader2 } from 'lucide-vue-next'

/** A library on its way to the console, and what became of it. */
const props = defineProps<{
  step: 'sending' | 'done' | 'stopped'
  tally: Tally
  total: number
  halt: Halt | null
  stopping: boolean
}>()
const emit = defineEmits<{ stop: []; close: [] }>()
const { t } = useI18n()

const percent = computed(() => Math.floor((props.tally.games / props.total) * 100))
const title = computed(() => t(`tools.library.${props.step === 'stopped' && props.halt ? 'part' : props.step}Title`))
/** What did not go as the preview said. */
const lines = computed(() => {
  const { keptPictures, keptAbouts, unread, missing } = props.tally
  return ([['keptPictures', keptPictures], ['keptAbouts', keptAbouts], ['unreadLeft', unread], ['missing', missing]] as const)
    .filter(([, n]) => n).map(([key, n]) => t(`tools.library.${key}`, n))
})

function close() {
  if (props.step !== 'sending') emit('close')
}
</script>

<template>
  <Modal :title="title" @close="close">
    <template v-if="props.step === 'sending'">
      <div class="shrink-0 space-y-2">
        <div class="flex items-center justify-between text-sm">
          <span class="truncate font-medium">{{ $t('tools.library.progress', { done: props.tally.games, total: props.total }, props.total) }}</span>
          <span class="ml-2 shrink-0 font-mono text-foreground/60">{{ percent }}%</span>
        </div>
        <Progress
          :value="percent"
          role="progressbar"
          :aria-label="title"
          :aria-valuenow="percent"
          aria-valuemin="0"
          aria-valuemax="100"
        />
      </div>
      <div v-if="props.stopping" role="status" class="flex items-start gap-3 text-sm">
        <Loader2 class="mt-0.5 h-4 w-4 shrink-0 animate-spin" />
        <span>{{ $t('tools.library.stopping') }}</span>
      </div>
      <p v-else class="text-sm text-muted-foreground">{{ $t('tools.library.sendingNote') }}</p>
    </template>

    <template v-else-if="props.step === 'done'">
      <dl class="grid shrink-0 gap-2 text-sm">
        <div class="flex justify-between gap-4">
          <dt class="text-muted-foreground">{{ $t('tools.library.picturesAdded') }}</dt>
          <dd class="font-medium tabular-nums">{{ props.tally.pictures }}</dd>
        </div>
        <div class="flex justify-between gap-4">
          <dt class="text-muted-foreground">{{ $t('tools.library.aboutsAdded') }}</dt>
          <dd class="font-medium tabular-nums">{{ props.tally.abouts }}</dd>
        </div>
      </dl>
      <p v-for="line in lines" :key="line" class="shrink-0 text-sm text-muted-foreground">{{ line }}</p>
      <div role="status" class="flex items-start gap-3 text-sm">
        <Check class="mt-0.5 h-4 w-4 shrink-0" />
        <span>{{ $t('tools.library.doneNext') }}</span>
      </div>
    </template>

    <template v-else>
      <ErrorNote v-if="props.halt">{{ $t(`tools.library.${props.halt}`) }}</ErrorNote>
      <p class="shrink-0 text-sm">
        {{ $t('tools.library.stoppedCount', {
          done: $t('tools.library.stoppedDone', props.tally.games), rest: $t('tools.library.stoppedRest', props.total - props.tally.games),
        }) }}
      </p>
      <p v-for="line in lines" :key="line" class="shrink-0 text-sm text-muted-foreground">{{ line }}</p>
      <p class="shrink-0 text-sm text-foreground/80">{{ $t('tools.library.again') }}</p>
    </template>

    <template #footer>
      <Button v-if="props.step === 'sending'" variant="outline" :disabled="props.stopping" @click="emit('stop')">{{ $t('tools.library.stop') }}</Button>
      <Button v-else @click="close">{{ $t('common.close') }}</Button>
    </template>
  </Modal>
</template>
