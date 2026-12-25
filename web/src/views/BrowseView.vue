<script setup lang="ts">
import { ref, onMounted, computed, watch, nextTick } from 'vue'
import { useRouter, useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { listFiles, createFolder, deleteFile, moveFile, downloadToDisk, type FileEntry } from '@/api/client'
import { platformName } from '@/api/platforms'
import { ensureRoom, uploadFiles } from '@/api/upload'
import FreeSpace from '@/components/FreeSpace.vue'
import { useFreeSpace } from '@/composables/useFreeSpace'
import { isLost, uploadErrorText } from '@/lib/uploadError'
import { confirm } from '@/lib/confirm'
import { keepingFocus } from '@/lib/focus'
import { formatSize, isPreviewable } from '@/lib/format'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Input from '@/components/ui/Input.vue'
import Progress from '@/components/ui/Progress.vue'
import ReadError from '@/components/ui/ReadError.vue'
import Breadcrumbs, { type Crumb } from '@/components/layout/Breadcrumbs.vue'
import { ArrowLeft, Upload, File as FileIcon, Folder, FolderPlus, CheckCircle, Trash2, MoveRight, Pencil, ChevronRight, XCircle, Ban, Loader2, Download, Eye } from 'lucide-vue-next'

const props = defineProps<{
  resource: string
  tag?: string
}>()

const router = useRouter()
const route = useRoute()
const { t } = useI18n()

const entries = ref<FileEntry[]>([])
const loading = ref(true)
/** The folder the console would not read. */
const loadError = ref('')
const uploading = ref(false)
const uploadProgress = ref(0)
const uploadResult = ref<string[]>([])
const abortUpload = ref<(() => void) | null>(null)
const fileInput = ref<HTMLInputElement>()
const dragOver = ref(false)
const uploadFileNames = ref('')
const uploadCurrentIndex = ref(0)
const uploadTotal = ref(0)
const uploadCancelled = ref(false)
const uploadWaiting = ref(false)
const uploadError = ref('')
const { refresh: refreshFree } = useFreeSpace()
type UploadStatus = 'pending' | 'uploading' | 'done' | 'failed' | 'cancelled'
const uploadQueue = ref<{ name: string; status: UploadStatus }[]>([])
const showNewFolder = ref(false)
const newFolderName = ref('')
const creatingFolder = ref(false)
const newFolderError = ref('')
/** A delete or a download of the list that failed. */
const listError = ref('')
const listErrorNote = ref<InstanceType<typeof ErrorNote>>()

/** Says it where the user is looking: the note sits above a list that may be long. */
function failedInList(said: string) {
  listError.value = said
  nextTick(() => listErrorNote.value?.$el.scrollIntoView({ block: 'nearest' }))
}
const deleting = ref<string | null>(null)
const downloading = ref<string | null>(null)
const movingEntry = ref<string | null>(null)
const moveBrowsePath = ref<string[]>([])
const moveFolders = ref<string[]>([])
const moveLoading = ref(false)
const moveError = ref('')
const moveFoldersError = ref('')
const renamingEntry = ref<string | null>(null)
const renameValue = ref('')
const renameError = ref('')
const subpath = computed<string[]>(() => {
  const p = route.query.path as string | undefined
  if (!p) return []
  return p.split('/').filter(Boolean)
})

const apiSegments = computed(() => [props.tag, ...subpath.value].filter(Boolean) as string[])

/**
 * The folder on screen. A change is for the one that was open when the user asked for it: another
 * may be opened before the change is over, with a file of the same name.
 */
const here = () => ({ page: route.name, resource: props.resource, segments: apiSegments.value })
type Place = ReturnType<typeof here>
const keyOf = (place: Place) => [place.resource, ...place.segments].join('/')
/** What went wrong there, with its place when another folder is on screen. */
const saidOf = (place: Place, name: string, said: string) =>
  (isShown(place) ? said : `${[...place.segments.slice(props.tag ? 1 : 0), name].join('/')} · ${said}`)
/** A folder of that place, or one below it, is on screen: it is no longer where the page thinks. */
const isInside = (place: Place, name: string) =>
  place.page === route.name && `${keyOf(here())}/`.startsWith(`${keyOf(place)}/${name}/`)
const isShown = (place: Place) => place.page === route.name && keyOf(place) === keyOf(here())

const atCardRoot = computed(() => props.resource === 'fs' && apiSegments.value.length <= 1)

const resourceLabel = computed(() => {
  if (props.resource === 'fs') return (route.query.label as string) || props.tag || 'fs'
  const labels: Record<string, string> = {
    roms: t('browse.resourceLabel.roms'), art: t('browse.resourceLabel.art'), saves: t('browse.resourceLabel.saves'),
    bios: t('browse.resourceLabel.bios'), wallpapers: t('browse.resourceLabel.wallpapers'),
    guides: t('browse.resourceLabel.guides'), overlays: t('browse.resourceLabel.overlays'),
  }
  return labels[props.resource] ?? props.resource
})

const breadcrumbs = computed(() => {
  const crumbs: { label: string; path: string[] }[] = []
  subpath.value.forEach((seg, i) => {
    crumbs.push({ label: seg, path: subpath.value.slice(0, i + 1) })
  })
  return crumbs
})

let lastLoad = 0

/** Without `showLoading`, the same folder is read again: a refusal leaves its list in place. */
async function load(showLoading = true) {
  const mine = ++lastLoad
  if (showLoading) {
    loading.value = true
    entries.value = []
  }
  loadError.value = ''
  try {
    const data = await listFiles(props.resource, ...apiSegments.value)
    // Another folder was opened meanwhile.
    if (mine !== lastLoad) return
    entries.value = data.entries
  } catch (e) {
    if (mine === lastLoad) loadError.value = uploadErrorText(e, t('browse.readFailed'))
  } finally {
    if (mine === lastLoad) loading.value = false
  }
}

/** Out of the list at once: it stays as it is when the console will not read the folder again. */
function gone(name: string) {
  entries.value = entries.value.filter(e => e.name !== name)
}

async function reload() {
  return load(false)
}

function routeFor(pathSegments: string[]) {
  const label = route.query.label as string | undefined
  const baseQuery = label ? { label } : {}
  const query = pathSegments.length ? { ...baseQuery, path: pathSegments.join('/') } : (label ? baseQuery : undefined)
  return {
    name: props.tag ? 'browse' : 'browse-flat',
    params: props.tag ? { resource: props.resource, tag: props.tag } : { resource: props.resource },
    query,
  }
}

function navigateTo(pathSegments: string[]) {
  router.push(routeFor(pathSegments))
}

const tagLabel = computed(() => (props.tag ? platformName(props.tag) : ''))

const rootLabel = computed(() => props.resource === 'fs'
  ? resourceLabel.value
  : `${resourceLabel.value}${props.tag ? `/${tagLabel.value}` : ''}`)

const crumbs = computed<Crumb[]>(() => {
  const items: Crumb[] = [{ label: rootLabel.value, to: routeFor([]) }]
  breadcrumbs.value.forEach((c, i) => {
    items.push({ label: c.label, to: i < breadcrumbs.value.length - 1 ? routeFor(c.path) : undefined })
  })
  return items
})

function openView(name: string) {
  router.push({
    name: 'file-view',
    query: {
      resource: props.resource,
      ...(props.tag ? { tag: props.tag } : {}),
      ...(subpath.value.length ? { path: subpath.value.join('/') } : {}),
      name,
      ...(route.query.label ? { label: route.query.label as string } : {}),
      rlabel: rootLabel.value,
    },
  })
}

function openFolder(name: string) {
  navigateTo([...subpath.value, name])
}

function goBack() {
  if (subpath.value.length > 0) {
    navigateTo(subpath.value.slice(0, -1))
  } else if (props.resource === 'fs') {
    router.push({ name: 'tools-files' })
  } else {
    router.push(props.tag ? { name: 'platform', params: { tag: props.tag } } : { name: 'dashboard', params: { tab: 'customization' } })
  }
}

function triggerUpload() {
  fileInput.value?.click()
}

async function doUpload(files: globalThis.File[]) {
  if (!files.length || uploading.value) return

  const to = here()
  uploading.value = true
  uploadWaiting.value = false
  uploadError.value = ''
  uploadFileNames.value = files[0]!.name
  uploadCancelled.value = false
  uploadProgress.value = 0
  uploadResult.value = []
  uploadTotal.value = files.length
  uploadCurrentIndex.value = 0
  uploadQueue.value = files.map((f) => ({ name: f.name, status: 'pending' as UploadStatus }))

  const uploaded: string[] = []
  let lost = false
  try {
    await ensureRoom(files)
    for (let i = 0; i < files.length; i++) {
      if (uploadCancelled.value) {
        for (let j = i; j < uploadQueue.value.length; j++) {
          uploadQueue.value[j]!.status = 'cancelled'
        }
        break
      }
      const file = files[i]!
      uploadCurrentIndex.value = i + 1
      uploadFileNames.value = file.name
      uploadProgress.value = 0
      uploadQueue.value[i]!.status = 'uploading'

      const { promise, abort } = uploadFiles(
        to.resource,
        to.segments,
        [file],
        {
          onProgress: (pct) => { uploadProgress.value = pct },
          onWaiting: (waiting) => { uploadWaiting.value = waiting },
        },
      )
      abortUpload.value = abort
      try {
        const result = await promise
        uploaded.push(...result.files)
        uploadQueue.value[i]!.status = 'done'
      } catch (e) {
        if (uploadCancelled.value) {
          uploadQueue.value[i]!.status = 'cancelled'
          for (let j = i + 1; j < uploadQueue.value.length; j++) {
            uploadQueue.value[j]!.status = 'cancelled'
          }
        } else {
          uploadQueue.value[i]!.status = 'failed'
          lost = isLost(e)
          uploadError.value = saidOf(to, file.name, uploadErrorText(e, t('fileSlot.uploadFailed')))
        }
        break
      } finally {
        abortUpload.value = null
      }
    }
    if (isShown(to)) uploadResult.value = uploaded
    // With the console gone, reloading would leave for the login page and hide why.
    if (uploaded.length && isShown(to) && !lost && !(uploadCancelled.value && uploadWaiting.value)) await reload()
  } catch (e) {
    uploadError.value = uploadErrorText(e, t('fileSlot.uploadFailed'))
  } finally {
    uploading.value = false
    abortUpload.value = null
    refreshFree()
  }
}

function cancelUpload() {
  uploadCancelled.value = true
  abortUpload.value?.()
}

async function handleDelete(entry: FileEntry) {
  const from = here()
  const title = entry.type === 'dir'
    ? t('browse.deleteFolderConfirm', { name: entry.name })
    : t('browse.deleteFileConfirm', { name: entry.name })
  if (!await confirm({ title, confirmLabel: t('common.delete'), destructive: true })) return
  deleting.value = entry.name
  listError.value = ''
  try {
    await deleteFile(from.resource, ...from.segments, entry.name)
    refreshFree()
    if (isInside(from, entry.name)) return await reload()
    if (!isShown(from)) return
    gone(entry.name)
    await reload()
  } catch (e) {
    const said = uploadErrorText(e, t('fileSlot.deleteFailed'))
    // Refused because it is gone already: the list shows it.
    if (isShown(from)) await reload()
    failedInList(saidOf(from, entry.name, said))
  } finally {
    deleting.value = null
  }
}

async function handleDownload(name: string) {
  const from = here()
  downloading.value = name
  listError.value = ''
  try {
    await downloadToDisk(props.resource, [...apiSegments.value, name], name)
  } catch (e) {
    failedInList(saidOf(from, name, uploadErrorText(e, t('fileSlot.downloadFailed'))))
  } finally {
    downloading.value = null
  }
}

/** The panel to move or rename an entry, below a list that may be long. */
const panel = ref<HTMLElement>()
/** The button that opened it. */
let opener: HTMLElement | undefined
/** A move or a rename is on its way: a second press sends nothing. */
const moving = ref(false)

async function showPanel() {
  await nextTick()
  panel.value?.scrollIntoView({ block: 'nearest' })
  panel.value?.querySelector<HTMLElement>('[data-first]')?.focus({ preventScroll: true })
}

/** Closed by the user, who goes back to the entry it was for. */
function leavePanel() {
  cancelMove()
  cancelRename()
  opener?.focus()
}

let lastMoveLoad = 0

async function loadMoveFolders() {
  const mine = ++lastMoveLoad
  moveLoading.value = true
  moveFoldersError.value = ''
  try {
    const segments = [props.tag, ...moveBrowsePath.value].filter(Boolean) as string[]
    const data = await listFiles(props.resource, ...segments)
    if (mine !== lastMoveLoad) return
    moveFolders.value = data.entries.filter(e => e.type === 'dir').map(e => e.name)
  } catch (e) {
    if (mine !== lastMoveLoad) return
    moveFolders.value = []
    moveFoldersError.value = uploadErrorText(e, t('browse.readFailed'))
  } finally {
    if (mine === lastMoveLoad) moveLoading.value = false
  }
}

async function startMove(name: string, button?: HTMLElement) {
  opener = button
  renamingEntry.value = null
  movingEntry.value = name
  moveBrowsePath.value = [...subpath.value]
  moveError.value = ''
  await showPanel()
  await loadMoveFolders()
  // Its folders make it taller. The user may have gone elsewhere in the page meanwhile.
  const seen = (panel.value?.getBoundingClientRect().top ?? Infinity) < window.innerHeight
  await nextTick()
  if (seen) panel.value?.scrollIntoView({ block: 'nearest' })
}

function cancelMove() {
  movingEntry.value = null
  moveBrowsePath.value = []
  moveFolders.value = []
  moveError.value = ''
}

async function moveBrowseInto(folder: string) {
  moveBrowsePath.value = [...moveBrowsePath.value, folder]
  await loadMoveFolders()
}

async function moveBrowseUp() {
  moveBrowsePath.value = moveBrowsePath.value.slice(0, -1)
  await loadMoveFolders()
}

async function moveBrowseToRoot() {
  moveBrowsePath.value = []
  await loadMoveFolders()
}

async function confirmMove() {
  const name = movingEntry.value
  if (!name || moving.value) return
  const from = here()
  const destRoot = props.resource === 'fs' ? [] : [props.tag]
  const destPath = [...destRoot, ...moveBrowsePath.value, name].filter(Boolean).join('/')
  const to = { ...from, segments: [props.tag, ...moveBrowsePath.value].filter(Boolean) as string[] }
  moving.value = true
  try {
    await moveFile(from.resource, [...from.segments, name], destPath)
    if (isShown(from)) {
      listError.value = ''
      if (keyOf(to) !== keyOf(from)) gone(name)
      if (movingEntry.value === name) cancelMove()
      await reload()
    } else if (isShown(to) || isInside(from, name)) {
      // Opened before the file was there, or before it went.
      await reload()
    }
  } catch (e) {
    const said = uploadErrorText(e, t('browse.moveFailed'))
    // Its panel may be closed, or be for another entry.
    if (isShown(from) && movingEntry.value === name) moveError.value = said
    else failedInList(saidOf(from, name, said))
  } finally {
    moving.value = false
  }
}

function startRename(name: string, button?: HTMLElement) {
  opener = button
  movingEntry.value = null
  renamingEntry.value = name
  renameValue.value = name
  renameError.value = ''
  return showPanel()
}

function cancelRename() {
  renamingEntry.value = null
  renameValue.value = ''
  renameError.value = ''
}

async function confirmRename() {
  const old = renamingEntry.value
  const name = renameValue.value.trim()
  if (!old || !name || moving.value) return
  if (name === old) { cancelRename(); return }
  const from = here()
  const destRoot = props.resource === 'fs' ? [] : [props.tag]
  const destPath = [...destRoot, ...subpath.value, name].filter(Boolean).join('/')
  moving.value = true
  try {
    await moveFile(from.resource, [...from.segments, old], destPath)
    if (isInside(from, old)) return await reload()
    if (!isShown(from)) return
    listError.value = ''
    entries.value = entries.value.map(e => (e.name === old ? { ...e, name } : e))
    if (renamingEntry.value === old) cancelRename()
    await reload()
  } catch (e) {
    const said = uploadErrorText(e, t('browse.renameFailed'))
    if (isShown(from) && renamingEntry.value === old) renameError.value = said
    else failedInList(saidOf(from, old, said))
  } finally {
    moving.value = false
  }
}

async function handleFiles(event: Event) {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files ?? [])
  input.value = ''
  await doUpload(files)
}

function onDrop(event: DragEvent) {
  dragOver.value = false
  doUpload(Array.from(event.dataTransfer?.files ?? []))
}

async function handleCreateFolder() {
  const name = newFolderName.value.trim()
  if (!name) return

  const inside = here()
  creatingFolder.value = true
  newFolderError.value = ''
  try {
    await createFolder(inside.resource, ...inside.segments, name)
    if (isShown(inside)) openFolder(name)
  } catch (e) {
    const said = uploadErrorText(e, t('browse.newFolderFailed'))
    if (isShown(inside) && showNewFolder.value) newFolderError.value = said
    else failedInList(saidOf(inside, name, said))
  } finally {
    creatingFolder.value = false
  }
}

watch(() => keyOf(here()), () => {
  listError.value = ''
  cancelMove()
  cancelRename()
  showNewFolder.value = false
  newFolderName.value = ''
  if (!uploading.value) {
    uploadResult.value = []
    uploadError.value = ''
  }
  load()
})

onMounted(() => load())
</script>

<template>
  <div class="mx-auto max-w-[1600px] p-6 space-y-6">
    <div class="flex flex-wrap items-center gap-3">
      <Button variant="ghost" size="icon" :aria-label="$t('common.back')" :title="$t('common.back')" @click="goBack">
        <ArrowLeft class="h-5 w-5" />
      </Button>
      <div class="flex-1 min-w-0">
        <Breadcrumbs :items="crumbs" />
      </div>
      <Button v-if="!['bios', 'wallpapers'].includes(props.resource)" variant="outline" size="sm" class="shrink-0" :aria-label="$t('common.newFolder')" :title="$t('common.newFolder')" @click="showNewFolder = !showNewFolder; newFolderError = ''">
        <FolderPlus class="h-4 w-4" />
        <span class="hidden sm:inline">{{ $t('common.newFolder') }}</span>
      </Button>
    </div>

    <div v-if="showNewFolder" class="flex items-center gap-2">
      <Input
        v-model="newFolderName"
        :placeholder="$t('common.folderName')"
        class="flex-1"
        @update:model-value="newFolderError = ''"
        @keydown.enter="handleCreateFolder"
      />
      <Button size="sm" :disabled="creatingFolder || !newFolderName.trim()" @click="handleCreateFolder">
        {{ $t('common.create') }}
      </Button>
      <Button variant="ghost" size="sm" @click="showNewFolder = false; newFolderName = ''; newFolderError = ''">
        {{ $t('common.cancel') }}
      </Button>
    </div>
    <ErrorNote v-if="showNewFolder && newFolderError">{{ newFolderError }}</ErrorNote>

    <div
      class="rounded-xl border-2 border-dashed p-6 text-center transition-all duration-150"
      :class="dragOver ? 'border-accent bg-accent/5' : 'border-border'"
      @dragover.prevent="dragOver = true"
      @dragleave="dragOver = false"
      @drop.prevent="onDrop"
    >
      <div class="space-y-3">
        <Upload class="h-8 w-8 mx-auto text-muted-foreground" />
        <div>
          <p class="text-sm text-muted-foreground">{{ $t('browse.dragFilesHere') }}</p>
          <button
            class="mt-1 text-sm font-medium text-foreground hover:text-muted-foreground cursor-pointer"
            :disabled="uploading"
            @click="triggerUpload"
          >
            {{ $t('browse.browseToUpload') }}
          </button>
          <input ref="fileInput" type="file" multiple class="hidden" @change="handleFiles" />
        </div>
        <FreeSpace />
      </div>
      <div v-if="uploading" class="mt-4 space-y-3">
        <div class="flex items-center justify-between text-sm">
          <span class="text-foreground font-medium truncate">
            {{ uploadFileNames }}<span v-if="uploadTotal > 1" class="text-muted-foreground font-normal"> {{ $t('browse.fileCountOfTotal', { current: uploadCurrentIndex, total: uploadTotal }) }}</span>
          </span>
          <span class="text-muted-foreground ml-2 shrink-0" :class="{ 'font-mono': !uploadWaiting }">{{ uploadWaiting ? $t('upload.waiting') : `${uploadProgress}%` }}</span>
        </div>
        <div class="flex items-center gap-3">
          <Progress :value="uploadProgress" class="flex-1" />
          <button
            class="shrink-0 rounded-lg border border-destructive/50 bg-destructive/10 px-3 py-1.5 text-xs font-semibold text-destructive hover:bg-destructive/20"
            @click="cancelUpload"
          >
            {{ $t('common.cancel') }}
          </button>
        </div>
        <div
          v-if="uploadQueue.length > 1"
          class="max-h-64 overflow-y-auto rounded-lg border border-border divide-y divide-border"
        >
          <div
            v-for="item in uploadQueue"
            :key="item.name"
            class="flex items-center gap-2 px-3 py-2 text-xs"
          >
            <CheckCircle v-if="item.status === 'done'" class="h-3.5 w-3.5 shrink-0 text-accent" />
            <Loader2 v-else-if="item.status === 'uploading'" class="h-3.5 w-3.5 shrink-0 text-accent animate-spin" />
            <XCircle v-else-if="item.status === 'failed'" class="h-3.5 w-3.5 shrink-0 text-destructive" />
            <Ban v-else-if="item.status === 'cancelled'" class="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <FileIcon v-else class="h-3.5 w-3.5 shrink-0 text-muted-foreground/60" />
            <span
              class="flex-1 truncate"
              :class="{
                'text-foreground font-medium': item.status === 'uploading' || item.status === 'done',
                'text-muted-foreground': item.status === 'pending' || item.status === 'cancelled',
                'text-destructive': item.status === 'failed',
              }"
            >{{ item.name }}</span>
          </div>
        </div>
      </div>
      <p v-if="uploadError" class="mt-3 text-sm text-destructive">{{ uploadError }}</p>
      <div v-if="uploadResult.length" class="mt-3 flex items-center justify-center gap-2 text-sm text-foreground">
        <CheckCircle class="h-4 w-4" />
        <span>{{ $t('browse.uploaded', uploadResult.length) }}</span>
      </div>
    </div>

    <ErrorNote v-if="listError" ref="listErrorNote" class="scroll-mt-28">{{ listError }}</ErrorNote>

    <div v-if="loading" class="text-sm text-muted-foreground py-8 text-center">{{ $t('common.loading') }}</div>
    <ReadError v-else-if="loadError" :retry="() => load()">{{ loadError }}</ReadError>
    <div v-else-if="!entries.length" class="text-sm text-muted-foreground py-8 text-center">{{ $t('browse.noFilesYet') }}</div>

    <div v-if="!loading && entries.length" class="rounded-xl border border-border overflow-hidden">
      <div
        v-for="(entry, idx) in entries"
        :key="entry.name"
        class="group flex flex-wrap sm:flex-nowrap items-center gap-3 max-sm:gap-y-1 px-4 py-3 hover:bg-muted/50"
        :class="[
          idx > 0 ? 'border-t border-border' : '',
          entry.type === 'dir' ? 'cursor-pointer' : '',
        ]"
        @click="entry.type === 'dir' ? openFolder(entry.name) : undefined"
      >
        <Folder v-if="entry.type === 'dir'" class="h-4 w-4 text-accent shrink-0" />
        <FileIcon v-else class="h-4 w-4 text-muted-foreground shrink-0" />
        <span class="flex-1 min-w-0 truncate max-sm:whitespace-normal max-sm:break-words text-sm">{{ entry.name }}</span>
        <span class="text-xs text-muted-foreground tabular-nums">{{ formatSize(entry.size) }}</span>
        <div class="flex items-center gap-3 max-sm:w-full max-sm:justify-end max-sm:gap-1 max-sm:-mb-2 max-sm:-mr-3 empty:hidden">
          <button
            v-if="entry.type === 'file' && isPreviewable(entry.name)"
            class="shrink-0 p-1 rounded text-muted-foreground/50 max-sm:text-muted-foreground hover:text-accent hover:bg-accent/10 transition-colors"
            :title="$t('common.view')"
            @click.stop="openView(entry.name)"
          >
            <Eye class="h-3.5 w-3.5" />
          </button>
          <button
            v-if="props.resource === 'fs' && entry.type === 'file'"
            class="shrink-0 p-1 rounded text-muted-foreground/50 max-sm:text-muted-foreground hover:text-accent hover:bg-accent/10 transition-colors"
            :title="$t('common.download')"
            :disabled="downloading === entry.name"
            @click.stop="handleDownload(entry.name)"
          >
            <Loader2 v-if="downloading === entry.name" class="h-3.5 w-3.5 animate-spin" />
            <Download v-else class="h-3.5 w-3.5" />
          </button>
          <button
            v-if="!(entry.type === 'dir' && atCardRoot)"
            class="shrink-0 p-1 rounded text-muted-foreground/50 max-sm:text-muted-foreground hover:text-accent hover:bg-accent/10 transition-colors"
            :title="$t('common.rename')"
            @click.stop="startRename(entry.name, $event.currentTarget as HTMLElement)"
          >
            <Pencil class="h-3.5 w-3.5" />
          </button>
          <button
            v-if="props.resource !== 'wallpapers' && !(entry.type === 'dir' && atCardRoot)"
            class="shrink-0 p-1 rounded text-muted-foreground/50 max-sm:text-muted-foreground hover:text-accent hover:bg-accent/10 transition-colors"
            :title="$t('common.move')"
            @click.stop="startMove(entry.name, $event.currentTarget as HTMLElement)"
          >
            <MoveRight class="h-3.5 w-3.5" />
          </button>
          <button
            v-if="!(entry.type === 'dir' && atCardRoot)"
            class="shrink-0 p-1 rounded text-muted-foreground/50 max-sm:text-muted-foreground hover:text-destructive hover:bg-destructive/10 transition-colors"
            :title="$t('common.delete')"
            :disabled="deleting === entry.name"
            @click.stop="keepingFocus(() => handleDelete(entry))"
          >
            <Trash2 class="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </div>

    <div v-if="renamingEntry" ref="panel" class="rounded-xl border border-accent/50 bg-card p-4 space-y-3">
      <p class="text-sm break-words">
        {{ $t('browse.renameLabel') }} <span class="font-semibold text-foreground">{{ renamingEntry }}</span>
      </p>
      <Input
        v-model="renameValue"
        data-first
        :placeholder="$t('browse.newName')"
        @keydown.enter="confirmRename"
        @keydown.escape="leavePanel"
      />
      <ErrorNote v-if="renameError">{{ renameError }}</ErrorNote>
      <div class="flex items-center gap-2">
        <Button size="sm" :disabled="moving || !renameValue.trim() || renameValue === renamingEntry" @click="confirmRename">{{ $t('common.rename') }}</Button>
        <Button variant="ghost" size="sm" @click="leavePanel">{{ $t('common.cancel') }}</Button>
      </div>
    </div>

    <div v-if="movingEntry" ref="panel" @keydown.escape="leavePanel" class="rounded-xl border border-accent/50 bg-card p-4 space-y-3">
      <p class="text-sm break-words">
        {{ $t('browse.moveLabel') }} <span class="font-semibold text-foreground">{{ movingEntry }}</span> {{ $t('browse.moveToSuffix') }}
      </p>

      <div class="flex items-center gap-1 text-sm text-muted-foreground flex-wrap">
        <button data-first class="hover:text-foreground font-medium" @click="moveBrowseToRoot">{{ resourceLabel }}{{ props.tag && props.resource !== 'fs' ? `/${tagLabel}` : '' }}</button>
        <template v-for="(seg, i) in moveBrowsePath" :key="i">
          <ChevronRight class="h-3.5 w-3.5 shrink-0" />
          <button
            class="min-w-0 max-sm:min-w-11 break-words text-left hover:text-foreground"
            :class="i === moveBrowsePath.length - 1 ? 'text-foreground font-medium' : ''"
            @click="moveBrowsePath = moveBrowsePath.slice(0, i + 1); loadMoveFolders()"
          >
            {{ seg }}
          </button>
        </template>
      </div>

      <div class="rounded-lg border border-border max-h-48 overflow-y-auto">
        <div v-if="moveLoading" class="p-3 text-sm text-muted-foreground text-center">{{ $t('common.loading') }}</div>
        <template v-else>
          <button
            v-if="moveBrowsePath.length > 0"
            class="flex items-center gap-2 w-full px-3 py-2 text-sm text-left hover:bg-muted/50 border-b border-border"
            @click="moveBrowseUp"
          >
            <ArrowLeft class="h-3.5 w-3.5 text-muted-foreground" />
            <span class="text-muted-foreground">..</span>
          </button>
          <ReadError v-if="moveFoldersError" class="m-2" :retry="loadMoveFolders">{{ moveFoldersError }}</ReadError>
          <div v-else-if="!moveFolders.length && moveBrowsePath.length === 0" class="p-3 text-sm text-muted-foreground text-center">
            {{ $t('browse.noSubfolders') }}
          </div>
          <button
            v-for="folder in moveFolders"
            :key="folder"
            class="flex items-center gap-2 w-full px-3 py-2 text-sm text-left hover:bg-muted/50 border-t border-border first:border-t-0"
            @click="moveBrowseInto(folder)"
          >
            <Folder class="h-3.5 w-3.5 text-accent shrink-0" />
            <span class="truncate">{{ folder }}</span>
            <ChevronRight class="h-3.5 w-3.5 text-muted-foreground ml-auto shrink-0" />
          </button>
        </template>
      </div>

      <ErrorNote v-if="moveError">{{ moveError }}</ErrorNote>
      <div class="flex items-center gap-2">
        <Button size="sm" :disabled="moving" @click="confirmMove">
          {{ $t('browse.moveHere') }}
        </Button>
        <Button variant="ghost" size="sm" @click="leavePanel">{{ $t('common.cancel') }}</Button>
      </div>
    </div>

  </div>
</template>
