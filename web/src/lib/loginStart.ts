import { normalizePin, pinComplete, pinFromSearch } from '@/lib/pin'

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
