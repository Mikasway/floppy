import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { keepFocus } from '@/lib/focus'

/** As much of an element as the focus needs. */
class Fake extends EventTarget {
  isConnected = true
  disabled = false
  tabIndex = 0
  style = { outline: '' }
  parentElement: Fake | null
  button: boolean
  constructor(parentElement: Fake | null, button = false) {
    super()
    this.parentElement = parentElement
    this.button = button
    all.push(this)
  }
  matches() { return this.disabled }
  removeAttribute() {}
  querySelectorAll() { return all.filter((el) => el.button && el.isConnected && el.parentElement === this) }
  focus() { if (this.isConnected && !this.disabled) page.activeElement = this }
}
let all: Fake[]
let page: EventTarget & { activeElement?: Fake, body?: Fake, querySelectorAll?: () => Fake[] }
let place: Fake
let button: Fake

/** Whether the page would do what the key asks. */
function press(type: 'keydown' | 'keyup', key: string, repeat = false) {
  return page.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { key, repeat }))
}
/** The browser gives the focus of what goes away to the page. */
function goes(el: Fake) {
  el.isConnected = false
  page.activeElement = page.body
}

beforeEach(() => {
  all = []
  page = new EventTarget()
  page.body = new Fake(null)
  page.querySelectorAll = () => all.filter((el) => el.button && el.isConnected)
  place = new Fake(page.body)
  button = new Fake(place, true)
  page.activeElement = button
  vi.stubGlobal('document', page)
  vi.stubGlobal('HTMLElement', Fake)
})
afterEach(() => vi.unstubAllGlobals())

describe('the Enter that closed a dialog', () => {
  beforeEach(() => keepFocus()())

  it('presses nothing more while it is held', () => {
    expect(press('keydown', 'Enter', true)).toBe(false)
    expect(press('keydown', 'Tab', true)).toBe(true)
  })

  it('is still held when another key is let go', () => {
    press('keyup', 'Tab')
    expect(press('keydown', 'Enter', true)).toBe(false)
  })

  it('presses again once it was let go', () => {
    expect(press('keydown', 'Enter')).toBe(true)
    press('keyup', 'Enter')
    expect(press('keydown', 'Enter', true)).toBe(true)
  })
})

describe('the focus of a button that went away', () => {
  it('goes to the one button left of its menu', () => {
    const menu = new Fake(place, true)
    const giveBack = keepFocus(true)
    goes(button)
    giveBack()
    expect(page.activeElement).toBe(menu)
  })

  it('does not go to a button that came meanwhile', () => {
    const giveBack = keepFocus(true)
    goes(button)
    new Fake(place, true)
    giveBack()
    expect(page.activeElement).toBe(place)
  })
})
