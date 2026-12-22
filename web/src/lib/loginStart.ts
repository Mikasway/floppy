import type { LoginProblem } from '@/lib/loginProblem'
import { normalizePin, pinComplete, pinFromSearch, PIN_LENGTH } from '@/lib/pin'

export interface LoginStart {
  /** Sent without asking: the PIN this device got in with last time. */
  kept: string | null
  /** Shown, and sent only when the user asks for it. */
  offered: string | null
}

function whole(pin: string | null): string | null {
  const digits = normalizePin(pin ?? '')
  return pinComplete(digits) ? digits.join('') : null
}

/**
 * What the login page does with the PINs it has when it opens. Anyone can write a link with a
 * PIN in it: sent on its own, a wrong one would use up the few tries of this device, and take
 * the place of the right PIN it may already have.
 */
export function loginStart(search: string, kept: string | null): LoginStart {
  return { kept: whole(kept), offered: whole(pinFromSearch(search)) }
}

/**
 * The digits once the user types over a PIN the link offered: a PIN of their own starts, with
 * nothing of the link's in it, so that it is never whole, and sent, after a single key.
 * `typed` is what the key brought; anything but one digit starts from nothing.
 */
export function ownPin(typed: string | null): string[] {
  const own: string[] = Array(PIN_LENGTH).fill('')
  if (typed && /^\d$/.test(typed)) own[0] = typed
  return own
}

/**
 * Whether the page offers to try the kept PIN again: the console did not answer about it, so it
 * may still be the right one, and nobody should have to scan the code again.
 */
export function triesKeptAgain(start: LoginStart, keptProblem: LoginProblem | null): boolean {
  return start.kept !== null && (keptProblem === 'busy' || keptProblem === 'connection')
}

/**
 * What "retry" sends: the PIN typed since, when it is still on the screen, as it is newer than
 * the kept one. Null when the page opens again from the kept one.
 */
export function pinToResend(shown: string[]): string | null {
  return pinComplete(shown) ? shown.join('') : null
}

/**
 * Whether the PIN of the link is shown, once the kept one was tried. `keptProblem` is what that
 * try ran into, null when the console refused it as wrong. Not while the kept PIN may still be
 * the right one: a busy console says nothing against it. Not when locked out, where no PIN gets
 * in. And not the very PIN that was just refused.
 */
export function offersLinkPin(start: LoginStart, keptProblem: LoginProblem | null): boolean {
  if (!start.offered) return false
  return !start.kept || (keptProblem === null && start.offered !== start.kept)
}
