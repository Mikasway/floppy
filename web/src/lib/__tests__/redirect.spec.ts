import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { redirectPath } from '@/lib/redirect'

const login = readFileSync(resolve(__dirname, '../../views/LoginView.vue'), 'utf8')

describe('where the login page goes once in', () => {
  it('goes back to the page that asked', () => {
    expect(redirectPath('/platform/GBA/bezels')).toBe('/platform/GBA/bezels')
    expect(redirectPath('/browse/fs/card?path=Docs')).toBe('/browse/fs/card?path=Docs')
  })

  it('goes home rather than back to the login page, which is empty by then', () => {
    for (const asked of ['/', '/?x', '/?pin=1234', '/#x', '//', '//?x', '', 'dashboard', 'http://x/', undefined, null, ['/a']]) {
      expect(redirectPath(asked), String(asked)).toBeNull()
    }
    expect(login).toContain('redirectPath(route.query.redirect)')
  })
})

describe('the boxes of the PIN', () => {
  it('each have a name', () => {
    expect(login).toContain(`:aria-label="$t('login.digit', { n: i + 1, total: PIN_LENGTH })"`)
  })

  it('do not shake for someone who asked for less motion', () => {
    expect(login).toMatch(/@media \(prefers-reduced-motion: reduce\) \{\s*\.animate-shake \{\s*animation: none;/)
  })
})
