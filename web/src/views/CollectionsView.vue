<script setup lang="ts">
import { nextTick, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowLeft, Image, Layers3, Pencil, Trash2, Upload } from 'lucide-vue-next'
import { buildPath, imageBlob } from '@/api/client'
import {
  changeCollectionCover, COVER_BYTES_MAX, deleteCollection, getCollection, listCollections, renameCollection,
  type CollectionDetail, type CollectionSummary,
} from '@/api/collections'
import { ConsoleRefusal } from '@/api/refusal'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Input from '@/components/ui/Input.vue'
import Modal from '@/components/ui/Modal.vue'
import ReadError from '@/components/ui/ReadError.vue'
import { confirm } from '@/lib/confirm'
import { consoleReason } from '@/lib/consoleReason'

const { t } = useI18n()
const collections = ref<CollectionSummary[]>([])
const selected = ref('')
const detail = ref<CollectionDetail>()
const coverUrl = ref('')
const loading = ref(true)
const detailLoading = ref(false)
const failed = ref(false)
const detailFailed = ref(false)
const busy = ref(false)
const renaming = ref(false)
const name = ref('')
const renameError = ref('')
const actionError = ref('')
const notice = ref('')
const reload = ref(0)
const heading = ref<HTMLElement>()
const upload = ref<HTMLInputElement>()

async function load(preferred = selected.value) {
  loading.value = true
  failed.value = false
  try {
    collections.value = await listCollections()
    selected.value = collections.value.find(row => row.name === preferred)?.name ?? collections.value[0]?.name ?? ''
  } catch {
    failed.value = true
  } finally {
    loading.value = false
  }
}

function select(collection: CollectionSummary) {
  if (selected.value !== collection.name) {
    selected.value = collection.name
    notice.value = ''
    actionError.value = ''
  }
}

watch([selected, reload], async ([collection], _old, onCleanup) => {
  const controller = new AbortController()
  onCleanup(() => controller.abort())
  detail.value = undefined
  detailFailed.value = false
  detailLoading.value = !!collection
  if (!collection) return
  try {
    const result = await getCollection(collection, controller.signal)
    if (!controller.signal.aborted) detail.value = result
  } catch {
    if (!controller.signal.aborted) detailFailed.value = true
  } finally {
    if (!controller.signal.aborted) detailLoading.value = false
  }
})

watch(() => detail.value?.cover, async (cover, _old, onCleanup) => {
  const controller = new AbortController()
  let objectUrl: string | null = null
  coverUrl.value = ''
  onCleanup(() => {
    controller.abort()
    if (objectUrl) URL.revokeObjectURL(objectUrl)
  })
  if (!cover) return
  try {
    objectUrl = await imageBlob(buildPath('wallpapers', cover), controller.signal)
    if (!objectUrl && !controller.signal.aborted) {
      objectUrl = await imageBlob(buildPath('wallpapers', 'Collections', cover), controller.signal)
    }
    if (controller.signal.aborted) {
      if (objectUrl) URL.revokeObjectURL(objectUrl)
    } else {
      coverUrl.value = objectUrl ?? ''
    }
  } catch {
    // The cart can have moved without the image it refers to.
  }
})

function say(error: unknown) {
  if (error instanceof ConsoleRefusal) {
    if (error.status === 413) return t('collections.tooBig')
    const reason = consoleReason(error.message)
    if (reason) return reason
  }
  return t('collections.writeFailed')
}

function openRename() {
  name.value = selected.value
  renameError.value = ''
  renaming.value = true
}

async function rename() {
  if (busy.value || !name.value.trim()) return
  busy.value = true
  renameError.value = ''
  actionError.value = ''
  try {
    const changed = await renameCollection(selected.value, name.value)
    renaming.value = false
    notice.value = t('collections.renamed', { name: changed.name })
    await load(changed.name)
    await nextTick()
    heading.value?.focus()
  } catch (error) {
    renameError.value = say(error)
  } finally {
    busy.value = false
  }
}

async function remove() {
  if (busy.value) return
  const name = selected.value
  busy.value = true
  actionError.value = ''
  try {
    if (!await confirm({
      title: t('collections.deleteTitle', { name }),
      body: t('collections.deleteBody'),
      confirmLabel: t('common.delete'),
      destructive: true,
    })) return
    await deleteCollection(name)
    notice.value = t('collections.deleted', { name })
    await load()
    await nextTick()
    heading.value?.focus()
  } catch (error) {
    actionError.value = say(error)
  } finally {
    busy.value = false
  }
}

async function setCover(file?: File) {
  if (busy.value) return
  notice.value = ''
  actionError.value = ''
  if (file && file.size > COVER_BYTES_MAX) {
    actionError.value = t('collections.tooBig')
    return
  }
  busy.value = true
  try {
    detail.value = await changeCollectionCover(selected.value, file)
    collections.value = collections.value.map(row => row.name === detail.value?.name ? detail.value : row)
    notice.value = t(file ? 'collections.coverSaved' : 'collections.coverReset')
  } catch (error) {
    actionError.value = say(error)
  } finally {
    busy.value = false
  }
}

function picked(event: Event) {
  const field = event.target as HTMLInputElement
  const file = field.files?.[0]
  field.value = ''
  if (file) void setCover(file)
}

async function retryDetail() {
  reload.value++
}

onMounted(() => load())
</script>

<template>
  <main class="mx-auto max-w-6xl space-y-5 px-4 py-6 sm:px-8 sm:py-8">
    <RouterLink :to="{ name: 'dashboard' }" class="inline-flex items-center gap-2 rounded text-sm text-muted-foreground hover:text-foreground focus-visible:outline-ring">
      <ArrowLeft class="size-4" aria-hidden="true" />
      {{ $t('dashboard.tabPlatforms') }}
    </RouterLink>
    <div>
      <h1 ref="heading" tabindex="-1" class="text-3xl font-semibold">{{ $t('collections.title') }}</h1>
      <p class="mt-1 text-sm text-muted-foreground">{{ $t('collections.intro') }}</p>
    </div>

    <p v-if="notice" role="status" class="rounded-lg border border-border bg-card px-4 py-3 text-sm">{{ notice }}</p>
    <ReadError v-if="failed" :retry="() => load()">{{ $t('collections.readFailed') }}</ReadError>
    <p v-else-if="loading" role="status" class="text-sm text-muted-foreground">{{ $t('common.loading') }}</p>
    <p v-else-if="!collections.length" class="rounded-xl border border-border bg-card p-5 text-muted-foreground">{{ $t('collections.empty') }}</p>
    <div v-else class="grid items-start gap-4 md:grid-cols-[minmax(12rem,1fr)_2.35fr]">
      <ul :aria-label="$t('collections.title')" class="divide-y divide-border overflow-hidden rounded-xl border border-border bg-card">
        <li v-for="collection in collections" :key="collection.name">
          <button
            type="button"
            :disabled="busy"
            :aria-current="selected === collection.name ? 'true' : undefined"
            :class="selected === collection.name ? 'bg-muted text-foreground' : 'text-muted-foreground'"
            class="flex w-full items-center gap-3 p-3.5 text-left hover:bg-muted focus-visible:z-10 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring disabled:cursor-wait"
            @click="select(collection)"
          >
            <Layers3 class="size-4 shrink-0" aria-hidden="true" />
            <span class="min-w-0 flex-1 break-words font-medium">{{ collection.name }}</span>
            <span class="shrink-0 text-xs tabular-nums">{{ $t('collections.games', collection.count) }}</span>
          </button>
        </li>
      </ul>

      <p v-if="detailLoading" role="status" class="text-sm text-muted-foreground">{{ $t('common.loading') }}</p>
      <ReadError v-else-if="detailFailed" :retry="retryDetail">{{ $t('collections.readFailed') }}</ReadError>
      <section v-else-if="detail" class="min-w-0 overflow-hidden rounded-xl border border-border bg-card" aria-labelledby="selected-collection">
        <div class="grid gap-4 p-4 sm:grid-cols-[minmax(8rem,10rem)_1fr] sm:gap-6 sm:p-5">
          <div class="grid h-44 place-items-center overflow-hidden rounded-lg border border-border bg-background">
            <img v-if="coverUrl" :src="coverUrl" :alt="$t('collections.coverFor', { name: detail.name })" class="block h-44 w-full object-contain" @error="coverUrl = ''" />
            <div v-else class="grid justify-items-center gap-2 p-3 text-center text-xs text-muted-foreground">
              <Image class="size-6" aria-hidden="true" />
              {{ $t(detail.cover ? 'collections.coverMissing' : 'collections.automatic') }}
            </div>
          </div>
          <div class="min-w-0 space-y-3">
            <h2 id="selected-collection" class="break-words text-xl font-semibold">{{ detail.name }}</h2>
            <p class="text-sm text-muted-foreground">{{ $t('collections.games', detail.count) }}</p>
            <div class="flex flex-wrap gap-2">
              <Button type="button" variant="outline" :disabled="busy" @click="openRename">
                <Pencil class="size-4" aria-hidden="true" />{{ $t('common.rename') }}
              </Button>
              <Button type="button" variant="outline" :disabled="busy" @click="upload?.click()">
                <Upload class="size-4" aria-hidden="true" />{{ $t('collections.upload') }}
              </Button>
              <Button type="button" variant="ghost" :disabled="busy" @click="remove">
                <Trash2 class="size-4" aria-hidden="true" />{{ $t('common.delete') }}
              </Button>
            </div>
            <input ref="upload" type="file" accept=".png,image/png" hidden @change="picked" />
            <p class="text-xs text-muted-foreground">{{ $t('collections.imageLimits') }}</p>
            <Button v-if="detail.cover" type="button" size="sm" variant="ghost" :disabled="busy" @click="setCover()">
              {{ $t('collections.resetCover') }}
            </Button>
            <ErrorNote v-if="actionError">{{ actionError }}</ErrorNote>
          </div>
        </div>

        <ol v-if="detail.games.length" class="list-decimal divide-y divide-border border-t border-border ps-10 pe-4 text-sm">
          <li v-for="game in detail.games" :key="game.system + '/' + game.name" class="ps-1 marker:text-muted-foreground">
            <div class="flex justify-between gap-3 py-2.5">
              <span class="min-w-0 break-words">{{ game.name }}</span>
              <span class="shrink-0 text-muted-foreground">{{ game.system }}</span>
            </div>
          </li>
        </ol>
        <p v-else class="border-t border-border p-4 text-sm text-muted-foreground">{{ $t('collections.noGames') }}</p>
      </section>
    </div>

    <Modal v-if="renaming" :title="$t('collections.renameTitle')" @close="!busy && (renaming = false)">
      <form id="rename-collection" class="space-y-2" @submit.prevent="rename">
        <label for="collection-name" class="text-sm font-medium">{{ $t('collections.name') }}</label>
        <Input id="collection-name" v-model="name" :disabled="busy" required />
        <ErrorNote v-if="renameError">{{ renameError }}</ErrorNote>
      </form>
      <template #footer>
        <Button type="button" variant="ghost" :disabled="busy" @click="renaming = false">{{ $t('common.cancel') }}</Button>
        <Button type="submit" form="rename-collection" :disabled="busy || !name.trim()">{{ $t('common.save') }}</Button>
      </template>
    </Modal>
  </main>
</template>
