<script setup lang="ts">
import { ref, onMounted, nextTick } from 'vue'
import { useRouter, useRoute } from 'vue-router'
import { setCredentials, clearCredentials, setAsideCredentials, getTags, refusalOf, PIN_KEY } from '@/api/client'
import { normalizePin, pinComplete, PIN_LENGTH } from '@/lib/pin'
import { loginStart, offersLinkPin, ownPin, pinToResend, triesKeptAgain } from '@/lib/loginStart'
import { LOGIN_TEXTS, loginProblem, problemInQuery, type LoginProblem } from '@/lib/loginProblem'
import { redirectPath } from '@/lib/redirect'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import Wordmark from '@/components/ui/Wordmark.vue'

const router = useRouter()
const route = useRoute()

const redirectTarget = redirectPath(route.query.redirect)

function proceed() {
  router.push(redirectTarget ?? { name: 'dashboard' })
}

const digits = ref<string[]>(Array(PIN_LENGTH).fill(''))
const digitRefs = ref<HTMLInputElement[]>([])
const pinError = ref(false)
/** What the last try ran into. Stays until the next one is answered. */
const problem = ref<LoginProblem | null>(null)
const loading = ref(false)
const checking = ref(true)
/** The PIN shown came with the link: it waits for the user to send it. */
const offered = ref(false)
/** The console did not answer about a PIN of this device, kept or typed: it can be sent again. */
const again = ref(false)
/** The PIN shown was typed and got no answer: it waits for "retry", like the one of a link. */
const unanswered = ref(false)
/** The same, of the kept PIN alone: what "retry" is left with once the typed one is changed. */
let keptUnanswered = false
const againButton = ref<InstanceType<typeof Button>>()
/** When the PIN of the link took the place of "retry", under the same finger. */
let offeredAt = -Infinity
const start = loginStart(window.location.search, localStorage.getItem(PIN_KEY))

onMounted(() => {
  problem.value = problemInQuery(route.query.error)
  if (window.location.search) {
    window.history.replaceState({}, '', window.location.pathname)
  }
  open()
})

/** Tries the kept PIN, then shows the one of the link if that one may be needed. */
async function open() {
  if (start.kept) {
    digits.value = normalizePin(start.kept)
    if (await connect(true)) return
  }
  keptUnanswered = triesKeptAgain(start, problem.value)
  again.value = keptUnanswered
  if (start.offered && offersLinkPin(start, problem.value)) {
    digits.value = normalizePin(start.offered)
    offered.value = true
    // Whatever the link says went wrong, the question to answer is whether this PIN is the right one.
    problem.value = null
  }

  checking.value = false
  // No focus on the button: a key meant for another page must not send the PIN of a link.
  if (!offered.value && !again.value) nextTick(() => digitRefs.value[0]?.focus())
}

async function retry() {
  if (pinToResend(digits.value)) await connect()
  else {
    await open()
    if (offered.value) offeredAt = performance.now()
  }
  // The button was off meanwhile, and lost the focus.
  if (again.value) nextTick(() => againButton.value?.$el.focus())
}

/** A second tap meant for "retry" must not send the PIN of a link. */
function sendOffered() {
  if (performance.now() - offeredAt > 500) connect()
}

function emptyDigits() {
  offered.value = false
  unanswered.value = false
  digits.value = Array(PIN_LENGTH).fill('')
}

function setDigitRef(el: unknown, i: number) {
  if (el instanceof HTMLInputElement) digitRefs.value[i] = el
}

/** True once in. */
async function connect(silent = false): Promise<boolean> {
  const pin = digits.value.join('')
  if (!pinComplete(digits.value)) return false

  loading.value = true
  try {
    setCredentials(pin)
    await getTags()
    proceed()
    return true
  } catch (err) {
    // A kept PIN is forgotten when the console refuses it, not when the console could not answer.
    if (!silent || refusalOf(err)) clearCredentials()
    else setAsideCredentials()
    // Nobody said no to a PIN of the link or of the user: it stays, ready to be sent again.
    if (refusalOf(err) || silent) emptyDigits()
    loading.value = false
    problem.value = loginProblem(err, silent)
    if (!silent) {
      const refused = refusalOf(err) !== null
      again.value = !refused && !offered.value
      unanswered.value = again.value
      if (refused) nextTick(() => digitRefs.value[0]?.focus())
    }
    if (refusalOf(err) && !silent) {
      pinError.value = true
      setTimeout(() => { pinError.value = false }, 600)
    }
    return false
  }
}

function onDigitInput(i: number, event: Event) {
  const input = event.target as HTMLInputElement
  let val = input.value.replace(/\D/g, '')

  if (offered.value || unanswered.value) {
    if (unanswered.value) again.value = keptUnanswered
    // A digit typed starts a new PIN: nothing of the one shown is sent with it.
    offered.value = false
    unanswered.value = false
    digits.value = ownPin(event instanceof InputEvent ? event.data : null)
    val = digits.value[0]!
    i = 0
    input.value = ''
    if (!val) digitRefs.value[0]?.focus()
  }

  if (val.length > 1) {
    const chars = val.slice(0, PIN_LENGTH - i).split('')
    chars.forEach((ch, offset) => {
      digits.value[i + offset] = ch
    })
    const next = Math.min(i + chars.length, PIN_LENGTH - 1)
    digitRefs.value[next]?.focus()
  } else {
    digits.value[i] = val
    if (val && i < PIN_LENGTH - 1) digitRefs.value[i + 1]?.focus()
  }

  if (pinComplete(digits.value)) connect()
}

function onDigitKeydown(i: number, event: KeyboardEvent) {
  if (event.key === 'Backspace' && !digits.value[i] && i > 0) {
    digits.value[i - 1] = ''
    digitRefs.value[i - 1]?.focus()
  }
}

function onDigitPaste(event: ClipboardEvent) {
  event.preventDefault()
  if (unanswered.value) again.value = keptUnanswered
  if (offered.value || unanswered.value) emptyDigits()
  const chars = normalizePin(event.clipboardData?.getData('text') ?? '').filter(Boolean)
  chars.forEach((ch, i) => { digits.value[i] = ch })
  const next = Math.min(chars.length, PIN_LENGTH - 1)
  digitRefs.value[next]?.focus()
  if (pinComplete(digits.value)) connect()
}
</script>

<template>
  <div class="flex min-h-screen items-center justify-center p-4">
    <Card class="w-full max-w-sm space-y-6">
      <div class="space-y-3 text-center">
        <Wordmark stacked class="mx-auto h-[124px] w-[164px]" />
        <template v-if="!checking">
          <div v-if="problem" class="space-y-1 pt-2 text-balance" role="alert">
            <p class="text-lg font-bold text-destructive">{{ $t(LOGIN_TEXTS[problem].what) }}</p>
            <p class="text-sm text-foreground">{{ $t(problem === 'busy' && (again || offered) ? 'login.retryLater' : LOGIN_TEXTS[problem].todo) }}</p>
          </div>
          <p v-else class="pt-2 text-balance text-lg font-semibold text-foreground">{{ $t(offered ? 'login.confirmPin' : 'login.enterPin') }}</p>
        </template>
      </div>

      <div v-if="!checking" class="space-y-2">
        <div class="flex justify-center gap-2" :class="{ 'animate-shake': pinError }" @paste="onDigitPaste">
          <input
            v-for="(_, i) in PIN_LENGTH"
            :key="i"
            :ref="(el) => setDigitRef(el, i)"
            type="text"
            inputmode="numeric"
            maxlength="2"
            :value="digits[i]"
            :aria-label="$t('login.digit', { n: i + 1, total: PIN_LENGTH })"
            :disabled="loading"
            class="h-12 w-12 rounded-lg border bg-background text-center text-lg font-mono font-bold text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 transition-colors"
            :class="pinError ? 'border-destructive' : 'border-input'"
            @input="onDigitInput(i, $event)"
            @keydown="onDigitKeydown(i, $event)"
          />
        </div>
      </div>

      <Button v-if="!checking && offered" size="lg" class="w-full" :disabled="loading" @click="sendOffered">
        {{ $t('login.connect') }}
      </Button>
      <Button v-else-if="!checking && again" ref="againButton" size="lg" class="w-full" :disabled="loading" @click="retry">
        {{ $t('common.retry') }}
      </Button>
    </Card>
  </div>
</template>

<style scoped>
.animate-shake {
  animation: shake 0.4s ease-in-out;
}
@media (prefers-reduced-motion: reduce) {
  .animate-shake {
    animation: none;
  }
}
@keyframes shake {
  0%, 100% { transform: translateX(0); }
  20% { transform: translateX(-6px); }
  40% { transform: translateX(6px); }
  60% { transform: translateX(-4px); }
  80% { transform: translateX(4px); }
}
</style>
