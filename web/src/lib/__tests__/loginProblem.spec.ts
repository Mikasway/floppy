import { describe, expect, it, vi } from 'vitest'
import * as client from '@/api/client'
import { i18n } from '@/i18n'
import { LOGIN_TEXTS, loginProblem, problemInQuery, refusedQuery } from '@/lib/loginProblem'

// This computer may speak French: the texts checked here are the English ones.
i18n.global.locale.value = 'en'

async function answered(status: number | null, kept = false) {
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {} })
  vi.stubGlobal('fetch', vi.fn(async () => {
    if (status === null) throw new TypeError('offline')
    return new Response('{}', { status })
  }))
  const e = await client.getTags().catch((x: unknown) => x)
  vi.unstubAllGlobals()
  return loginProblem(e, kept)
}

describe('login page', () => {
  it('tells a wrong PIN, a lock, a busy console and a lost one apart', async () => {
    expect(await answered(401)).toBe('wrong')
    expect(await answered(429)).toBe('locked')
    expect(await answered(503)).toBe('busy')
    expect(await answered(null)).toBe('connection')
  })

  it('does not call a PIN kept from last time wrong, but still says it is locked', async () => {
    expect(await answered(401, true)).toBeNull()
    expect(await answered(429, true)).toBe('locked')
  })

  it('says what to do once locked', () => {
    const { t } = i18n.global
    expect(t(LOGIN_TEXTS.locked.what)).toBe('Too many wrong PINs.')
    expect(t(LOGIN_TEXTS.locked.todo)).toContain('Close Gamebit on the console and open it again')
    expect(t(LOGIN_TEXTS.wrong.what)).toBe('Wrong PIN.')
  })

  it('carries a lock met on another page', () => {
    expect(problemInQuery(refusedQuery('Locked', '/x').error)).toBe('locked')
    expect(problemInQuery(refusedQuery('Unauthorized', '/x').error)).toBeNull()
    expect(refusedQuery('Locked', '/x').redirect).toBe('/x')
  })
})
