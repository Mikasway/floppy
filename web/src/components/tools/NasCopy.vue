<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { request } from '@/api/client'
import Button from '@/components/ui/Button.vue'
import Input from '@/components/ui/Input.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'

type Fault = 'address' | 'credentials' | 'full' | 'unreachable' | 'refused' | 'readonly' | 'store' | 'card' | 'limit' | 'interrupted'
interface Status { address: string | null; lastGood: string; error: Fault | null; pending: boolean; paused: boolean; missing: number }

const { t } = useI18n()
const api = '/api/nas'
const status = ref<Status | null>(null)
const address = ref('')
const username = ref('')
const password = ref('')
const busy = ref(false)
const error = ref('')
let timer: ReturnType<typeof setInterval> | undefined

async function update() {
  const response = await request(api, { cache: 'no-store' }, true)
  if (!response.ok) return
  const next = await response.json() as Status
  if (status.value === null && next.address) address.value = next.address
  status.value = next
}

onMounted(() => {
  const refresh = () => { if (!busy.value) void update().catch(() => undefined) }
  refresh()
  timer = setInterval(refresh, 4000)
})
onUnmounted(() => { if (timer !== undefined) clearInterval(timer) })

async function act(action: 'test' | 'copy' | 'remove') {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    const response = await request(action === 'remove' ? api : api + '/' + action, {
      method: action === 'remove' ? 'DELETE' : 'POST',
      ...(action === 'test' ? {
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ address: address.value.trim(), username: username.value, password: password.value }),
      } : {}),
    }, true)
    if (!response.ok) {
      const problem = await response.json().catch(() => null) as { error?: Fault } | null
      error.value = problem?.error ? t('tools.nas.errors.' + problem.error) : t('tools.nas.failed')
      return
    }
    if (action === 'remove') {
      address.value = ''
      username.value = ''
    }
    await update()
  } catch {
    error.value = t('tools.nas.failed')
  } finally {
    password.value = ''
    busy.value = false
  }
}
</script>

<template>
  <section v-if="status" class="rounded-xl border border-border bg-card p-5 space-y-4">
    <div>
      <h2 class="font-semibold">{{ $t('tools.nas.title') }}</h2>
      <p class="text-sm text-muted-foreground">{{ $t('tools.nas.note') }}</p>
    </div>
    <form class="space-y-3" @submit.prevent="act('test')">
      <div class="grid gap-3 sm:grid-cols-2">
        <label class="block text-sm sm:col-span-2">
          {{ $t('tools.nas.address') }}
          <Input v-model="address" class="mt-1" placeholder="https://nas.example/dav/" maxlength="1024" required />
        </label>
        <label class="block text-sm">
          {{ $t('tools.nas.username') }}
          <Input v-model="username" class="mt-1" autocomplete="username" maxlength="256" />
        </label>
        <label class="block text-sm">
          {{ $t('tools.nas.password') }}
          <Input v-model="password" class="mt-1" type="password" autocomplete="new-password" maxlength="512" />
        </label>
      </div>
      <div class="flex flex-wrap gap-2">
        <Button type="submit" :disabled="busy || !address.trim()">{{ $t('tools.nas.test') }}</Button>
        <Button type="button" variant="outline" :disabled="busy || !status.address || status.pending" @click="act('copy')">
          {{ $t('tools.nas.copy') }}
        </Button>
        <Button v-if="status.address" type="button" variant="outline" :disabled="busy" @click="act('remove')">
          {{ $t('tools.nas.remove') }}
        </Button>
      </div>
    </form>
    <div aria-live="polite">
      <p v-if="!status.address" class="text-sm text-muted-foreground">{{ $t('tools.nas.off') }}</p>
      <p v-else-if="status.lastGood" class="text-sm text-muted-foreground">
        {{ $t('tools.nas.lastGood', { date: status.lastGood }) }}
      </p>
      <p v-else-if="!status.paused && !status.missing" class="text-sm text-muted-foreground">{{ $t('tools.nas.first') }}</p>
      <p v-if="status.missing" class="text-sm">{{ $t('tools.nas.missing', { count: status.missing }) }}</p>
      <p v-if="status.paused && !status.pending" class="text-sm text-muted-foreground">{{ $t('tools.nas.paused') }}</p>
      <p v-if="status.pending" class="text-sm text-muted-foreground">{{ $t('tools.nas.pending') }}</p>
      <ErrorNote v-if="error || status.error">{{ error || $t('tools.nas.errors.' + status.error) }}</ErrorNote>
    </div>
  </section>
</template>
