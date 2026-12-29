<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { refusalOf, StaleListError, type GameRef } from '@/api/client'
import { findPicture, readPictures, usePicture, type Picture, type Pictures } from '@/api/pictures'
import { regionText, sourceText } from '@/lib/pictureOrigin'
import { toast } from '@/lib/toast'
import { uploadErrorText } from '@/lib/uploadError'
import PicturePreview from '@/components/game/PicturePreview.vue'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Modal from '@/components/ui/Modal.vue'

/** Where the game's picture comes from, and another in its place: seen first, then chosen. */
const props = defineProps<{ game: GameRef; name: string }>()
const emit = defineEmits<{ changed: []; close: [] }>()
const { t } = useI18n()

type Found = Picture | 'looking' | 'none' | 'failed'
const all = ref<Pictures | null>(null)
const found = reactive<Record<string, Found>>({})
const error = ref('')
const busy = ref(false)

/** The page is left for a refused PIN, or for a list that changed: each says why. */
const said = (e: unknown) => !!refusalOf(e) || e instanceof StaleListError
const picture = (source: string) => {
  const one = found[source]
  return typeof one === 'object' ? one : undefined
}

async function load() {
  try {
    all.value = await readPictures(props.game)
  } catch (e) {
    if (!said(e)) error.value = t('pictures.loadFailed')
  }
}
onMounted(load)

async function look(source: string) {
  if (found[source] === 'looking') return
  found[source] = 'looking'
  try {
    found[source] = await findPicture(props.game, source) ?? 'none'
  } catch {
    found[source] = 'failed'
  }
}

async function take({ id }: Picture) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    await usePicture(props.game, id)
    toast(t('pictures.used'))
    emit('changed')
    emit('close')
  } catch (e) {
    if (!said(e)) error.value = uploadErrorText(e, t('pictures.useFailed'))
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal :title="$t('pictures.dialogTitle', { name })" @close="busy || emit('close')">
    <ErrorNote v-if="error">{{ error }}</ErrorNote>
    <p v-if="!all && !error" class="text-sm text-muted-foreground">{{ $t('common.loading') }}</p>
    <template v-if="all">
      <section class="grid shrink-0 gap-2 text-sm">
        <h3 class="font-semibold">{{ $t('pictures.now') }}</h3>
        <div v-if="all.current" class="flex items-center gap-3">
          <PicturePreview :game="game" :id="all.current.id" :name="name" />
          <p class="min-w-0 break-words text-muted-foreground">
            {{ $t('pictures.origin', { source: sourceText(all.current.source) }) }}<br />
            {{ $t('pictures.region', { region: regionText(all.current) }) }}
          </p>
        </div>
        <p v-else class="text-muted-foreground">{{ $t('pictures.none') }}</p>
      </section>

      <section class="grid shrink-0 gap-2 text-sm">
        <h3 class="font-semibold">{{ $t('pictures.others') }}</h3>
        <p v-if="!all.sources.length" class="text-muted-foreground">{{ $t('pictures.noSource') }}</p>
        <template v-else>
          <p class="text-muted-foreground">{{ $t('pictures.othersNote') }}</p>
          <ul class="divide-y divide-border rounded-lg border border-border bg-surface-sunken px-3">
            <li v-for="source in all.sources" :key="source" class="grid gap-2 py-2">
              <div class="flex min-h-8 items-center justify-between gap-3">
                <span class="min-w-0 break-words font-medium">{{ sourceText(source) }}</span>
                <span v-if="found[source] === 'looking'" role="status" class="shrink-0 text-muted-foreground">{{ $t('pictures.looking') }}</span>
                <span v-else-if="found[source] === 'none'" role="status" class="shrink-0 text-muted-foreground">{{ $t('pictures.notFound') }}</span>
                <Button v-else-if="!picture(source)" variant="outline" size="sm" class="shrink-0" :aria-label="$t('pictures.seeAt', { source: sourceText(source) })" @click="look(source)">
                  {{ $t(found[source] === 'failed' ? 'common.retry' : 'pictures.see') }}
                </Button>
              </div>
              <p v-if="found[source] === 'failed'" role="status" class="text-destructive">{{ $t('pictures.unreachable') }}</p>
              <div v-if="picture(source)" class="flex items-center gap-3">
                <PicturePreview :key="picture(source)!.id" :game="game" :id="picture(source)!.id" :name="sourceText(source)" />
                <div class="min-w-0 space-y-2">
                  <p class="break-words text-muted-foreground">{{ $t('pictures.region', { region: regionText(picture(source)!) }) }}</p>
                  <p v-if="picture(source)!.id === all.current?.id" class="text-muted-foreground">{{ $t('pictures.now') }}</p>
                  <Button v-else size="sm" :disabled="busy" @click="take(picture(source)!)">{{ $t('pictures.use') }}</Button>
                </div>
              </div>
            </li>
          </ul>
        </template>
      </section>

      <section v-if="all.previous.length" class="grid shrink-0 gap-2 text-sm">
        <h3 class="font-semibold">{{ $t('pictures.previous') }}</h3>
        <ul class="divide-y divide-border rounded-lg border border-border bg-surface-sunken px-3">
          <li v-for="one in all.previous" :key="one.id" class="flex items-center gap-3 py-2">
            <PicturePreview :game="game" :id="one.id" :name="sourceText(one.source)" />
            <div class="min-w-0 space-y-2">
              <p class="break-words text-muted-foreground">
                {{ $t('pictures.origin', { source: sourceText(one.source) }) }}<br />
                {{ $t('pictures.region', { region: regionText(one) }) }}
              </p>
              <Button variant="outline" size="sm" :disabled="busy" @click="take(one)">{{ $t('pictures.putBack') }}</Button>
            </div>
          </li>
        </ul>
      </section>
    </template>
    <template #footer>
      <Button variant="ghost" :disabled="busy" @click="emit('close')">{{ $t('common.close') }}</Button>
    </template>
  </Modal>
</template>
