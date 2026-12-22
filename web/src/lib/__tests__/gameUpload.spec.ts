import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { refusalOf, setConnectionErrorHandler, setCredentials, setUnauthorizedHandler } from '@/api/client'
import { uploadGameArt, uploadGameGuide, uploadGameSave } from '@/api/gameUpload'
import { uploadErrorText } from '@/lib/uploadError'

const file = new File(['0123'], 'Émeraude & co.sav')
const leave = vi.fn()

beforeEach(() => setConnectionErrorHandler(leave))
afterEach(() => {
  leave.mockReset()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

function answers(status: number, error = 'x') {
  vi.stubGlobal('fetch', vi.fn(async () => Response.json({ error }, { status })))
}

async function told(sent: Promise<unknown>): Promise<string> {
  return uploadErrorText(await sent.catch((e: unknown) => e), 'Upload failed')
}

describe('uploads from the page of a game', () => {
  it('sends the bytes and reads the answer', async () => {
    const send = vi.fn(async (_path: string, _init: RequestInit) => Response.json({ ok: true, resumeCores: ['mgba'] }))
    vi.stubGlobal('fetch', send)
    expect(await uploadGameSave('GBA', 8, file)).toEqual({ ok: true, resumeCores: ['mgba'] })
    const [path, init] = send.mock.calls[0]!
    expect(path).toBe('/api/games/GBA/8/saves?name=%C3%89meraude%20%26%20co.sav')
    expect((init.body as ArrayBuffer).byteLength).toBe(4)
  })

  it('says each refusal in words', async () => {
    answers(413)
    expect(await told(uploadGameGuide('GBA', 8, file))).toBe('This file is too big, so it was not saved on the card.')
    answers(507)
    expect(await told(uploadGameSave('GBA', 8, file))).toBe('Not enough space on the card. Delete something, then send the file again.')
    answers(503)
    expect(await told(uploadGameSave('GBA', 8, file))).toContain('The console is busy')
    answers(400, 'label must be a png')
    expect(await told(uploadGameArt('GBA', 8, file))).toBe('Upload failed: label must be a png')
  })

  it('stays on the page to say that the link was cut', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    const text = await told(uploadGameSave('GBA', 8, file))
    expect(text).toContain('The console stopped answering')
    expect(text).not.toContain('resume')
    expect(leave).not.toHaveBeenCalled()
  })

  it('does not wait forever for a link that died in silence', async () => {
    vi.useFakeTimers()
    vi.stubGlobal('fetch', vi.fn((_path: string, init: RequestInit) => new Promise((_, reject) => {
      init.signal!.addEventListener('abort', () => reject(new DOMException('late', 'AbortError')))
    })))
    const text = told(uploadGameSave('GBA', 8, file))
    await vi.advanceTimersByTimeAsync(200_000)
    expect(await text).toContain('The console stopped answering')
  })

  it('refuses a label the console will not take before sending it', async () => {
    const send = vi.fn()
    vi.stubGlobal('fetch', send)
    const big = new File([new Uint8Array(8 * 1024 * 1024 + 1)], 'label.png')
    expect(await told(uploadGameArt('GBA', 8, big))).toContain('This file is too big')
    expect(send).not.toHaveBeenCalled()
  })

  it('goes to the login page when the link was cut over a refused PIN', async () => {
    vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {} })
    const out = vi.fn()
    setUnauthorizedHandler(out)
    setCredentials('1234')
    vi.stubGlobal('fetch', vi.fn(async (_path: string, init: RequestInit) => {
      if (init.method === 'POST') throw new TypeError('reset')
      return new Response('', { status: 401 })
    }))
    await told(uploadGameSave('GBA', 8, file))
    await vi.waitFor(() => expect(out).toHaveBeenCalledWith('Unauthorized'))
  })

  it('forgets a refused upload once something else is done', () => {
    const src = (name: string) => readFileSync(resolve(__dirname, '../..', name), 'utf8')
    const clears = (name: string) => src(name).match(/uploadError\.value = ''/g)?.length
    expect(clears('components/game/SavesTab.vue')).toBe(2)
    expect(clears('components/game/GuidesTab.vue')).toBe(2)
    expect(clears('views/GameDetailView.vue')).toBe(3)
  })

  it('leaves a refused PIN to the login page', async () => {
    vi.stubGlobal('localStorage', { removeItem: () => {} })
    answers(429)
    const e = await uploadGameSave('GBA', 8, file).catch((x: unknown) => x)
    expect(refusalOf(e)).toBe('Locked')
  })
})
