import { nextTick } from 'vue'

const lost = () => !document.activeElement || document.activeElement === document.body

/** The Enter that closed a dialog may be held down: until it is let go, it presses nothing more. */
function ignoreHeldEnter() {
  const capture = { capture: true }
  const held = (e: KeyboardEvent) => { if (e.repeat && e.key === 'Enter') e.preventDefault() }
  const letGo = (e: KeyboardEvent) => {
    if (e.key !== 'Enter') return
    document.removeEventListener('keydown', held, capture)
    document.removeEventListener('keyup', letGo, capture)
  }
  document.addEventListener('keydown', held, capture)
  document.addEventListener('keyup', letGo, capture)
}

/** Something that is not pressed by the Enter still down. It has no ring, and is left as it was. */
function focusPlace(place: HTMLElement) {
  place.tabIndex = -1
  place.style.outline = 'none'
  place.addEventListener('blur', () => {
    place.removeAttribute('tabindex')
    place.style.outline = ''
  }, { once: true })
  place.focus({ preventScroll: true })
}

/**
 * Remembers what has the focus and what it is in. The function returned gives it back once it is lost:
 * to what had it, or to the place it was in. `menu` tries the one button left there first.
 */
export function keepFocus(menu = false): () => void {
  if (lost()) return () => {}
  const from: Element[] = []
  for (let at = document.activeElement; at; at = at.parentElement) from.push(at)
  // A button that came meanwhile, such as Retry, is not to be pressed by the Enter still down.
  const there = new Set(document.querySelectorAll('button, a[href]'))
  return () => {
    ignoreHeldEnter()
    // Unless the page, or the user, gave it to something else.
    if (!lost()) return
    const place = from.find((el) => el.isConnected && !el.matches(':disabled'))
    if (!(place instanceof HTMLElement)) return
    const buttons = place.querySelectorAll<HTMLElement>('button, a[href]')
    const near = menu && buttons.length === 1 && there.has(buttons[0]!) ? buttons[0]! : place
    near.focus({ preventScroll: true })
    if (lost()) focusPlace(place)
  }
}

/** Does a job that may take away the button that asked for it, then gives the focus back. */
export async function keepingFocus(job: () => Promise<unknown>) {
  const giveBack = keepFocus()
  await job()
  await nextTick()
  giveBack()
}
