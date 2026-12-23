import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  refusalOf, setConnectionErrorHandler, setCredentials, setStaleListHandler, setUnauthorizedHandler, StaleListError,
} from '@/api/client'
import { uploadGameArt, uploadGameGuide, uploadGameSave } from '@/api/gameUpload'
import { i18n } from '@/i18n'
import { uploadErrorText } from '@/lib/uploadError'

// This computer may speak French: the texts checked here are the English ones.
i18n.global.locale.value = 'en'

const save = new File(['0123'], 'Émeraude & co.SAV')
const guide = new File(['0123'], 'a.txt')
const label = new File(['0123'], 'a.png')
const leave = vi.fn()
const login = vi.fn()

/** How the console takes the next send. */
let play: (xhr: FakeXhr) => void
let sent: FakeXhr[]

class FakeXhr extends EventTarget {
  upload = new EventTarget()
  status = 0
  responseText = '{}'
  url = ''
  body: unknown
  open(_method: string, url: string) { this.url = url }
  setRequestHeader() {}
  abort() { this.dispatchEvent(new Event('abort')) }
  send(body: unknown) {
    this.body = body
    sent.push(this)
    play(this)
  }
  sentSoFar(loaded: number) { this.upload.dispatchEvent(Object.assign(new Event('progress'), { loaded })) }
  answer(status: number, body: object) {
    this.status = status
    this.responseText = JSON.stringify(body)
    this.dispatchEvent(new Event('load'))
  }
}

const answers = (status: number, error = 'x') => { play = (x) => x.answer(status, { error }) }

beforeEach(() => {
  sent = []
  setConnectionErrorHandler(leave)
  setUnauthorizedHandler(login)
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {} })
  vi.stubGlobal('XMLHttpRequest', FakeXhr)
  vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
  setCredentials('1234')
})
afterEach(() => {
  leave.mockReset()
  login.mockReset()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const game = { tag: 'GBA', id: 8, rom: 'Red & co.gba' }

async function told(sending: Promise<unknown>): Promise<string> {
  return uploadErrorText(await sending.catch((e: unknown) => e), 'Upload failed')
}

describe('uploads from the page of a game', () => {
  it('sends the bytes, because Safari hangs on a file body, and reads the answer', async () => {
    play = (x) => x.answer(200, { ok: true, resumeCores: ['mgba'] })
    expect(await uploadGameSave(game, save)).toEqual({ ok: true, resumeCores: ['mgba'] })
    expect(sent[0]!.url).toBe('/api/games/GBA/8/saves?name=%C3%89meraude%20%26%20co.SAV&rom=Red%20%26%20co.gba')
    expect(sent[0]!.body).toBeInstanceOf(ArrayBuffer)
    expect((sent[0]!.body as ArrayBuffer).byteLength).toBe(4)
  })

  it('says each refusal in words', async () => {
    answers(413)
    expect(await told(uploadGameSave(game, save))).toBe('This file is too big, so it was not saved on the card.')
    answers(507)
    expect(await told(uploadGameSave(game, save))).toBe('Not enough space on the card. Delete something, then send the file again.')
    answers(503)
    expect(await told(uploadGameSave(game, save))).toContain('The console is busy')
    answers(400, 'label must be a png')
    expect(await told(uploadGameArt(game, label))).toBe('Upload failed: label must be a png')
  })

  it('leaves the page of the game when another one took its place, and never sends again', async () => {
    const left = vi.fn()
    setStaleListHandler(left)
    answers(409, 'the game at that id has changed')
    for (const send of [() => uploadGameSave(game, save), () => uploadGameGuide(game, guide), () => uploadGameArt(game, label)]) {
      expect(await send().catch((e: unknown) => e)).toBeInstanceOf(StaleListError)
    }
    expect(left.mock.calls).toEqual([[game], [game], [game]])
    expect(sent).toHaveLength(3)
  })

  it('refuses what the console will not take before sending it', async () => {
    const big = (name: string, mib: number) => new File([new Uint8Array(mib * 1024 * 1024 + 1)], name)
    expect(await told(uploadGameArt(game, big('a.png', 8)))).toContain('This file is too big')
    expect(await told(uploadGameGuide(game, big('a.txt', 4)))).toContain('This file is too big')
    expect(await told(uploadGameSave(game, guide))).toBe('Choose a .sav / .srm file.')
    expect(await told(uploadGameGuide(game, save))).toBe('Choose a .txt file.')
    expect(sent).toHaveLength(0)
  })

  it('stays on the page to say that the link was cut', async () => {
    play = (x) => x.dispatchEvent(new Event('error'))
    const text = await told(uploadGameSave(game, save))
    expect(text).toContain('The console stopped answering')
    expect(text).toContain('may not be saved')
    expect(leave).not.toHaveBeenCalled()
  })

  it('says busy, not the Wi-Fi, when a cut link hides a console that still answers', async () => {
    play = (x) => x.dispatchEvent(new Event('error'))
    vi.stubGlobal('fetch', vi.fn(async () => Response.json({ error: 'busy' }, { status: 503 })))
    const text = await told(uploadGameSave(game, save))
    expect(text).toContain('The console is busy')
    expect(text).not.toContain('Wi-Fi')
  })

  it('blames neither the console nor the Wi-Fi when the link is back', async () => {
    play = (x) => x.dispatchEvent(new Event('error'))
    vi.stubGlobal('fetch', vi.fn(async () => Response.json({ tags: [] })))
    expect(await told(uploadGameSave(game, save))).toBe('The upload was interrupted, so the file may not be saved. Send it again.')
  })

  it('lets a slow link finish, however long it takes', async () => {
    vi.useFakeTimers()
    play = async (x) => {
      for (let i = 1; i <= 20; i++) {
        await new Promise((r) => setTimeout(r, 20_000))
        x.sentSoFar(i / 5)
      }
      x.answer(200, { ok: true })
    }
    const text = uploadGameArt(game, label).then(() => 'sent', (e: unknown) => uploadErrorText(e, 'failed'))
    await vi.advanceTimersByTimeAsync(500_000)
    expect(await text).toBe('sent')
  })

  it('does not wait forever for a link that died in silence', async () => {
    vi.useFakeTimers()
    play = () => {}
    const text = told(uploadGameSave(game, save))
    await vi.advanceTimersByTimeAsync(40_000)
    expect(await text).toContain('The console stopped answering')
  })

  it('leaves a refused PIN to the login page', async () => {
    answers(429)
    const e = await uploadGameSave(game, save).catch((x: unknown) => x)
    expect(refusalOf(e)).toBe('Locked')
    expect(login).toHaveBeenCalledWith('Locked')
  })

  it('goes to the login page when the link was cut over a refused PIN', async () => {
    play = (x) => x.dispatchEvent(new Event('error'))
    vi.stubGlobal('fetch', vi.fn(async () => new Response('', { status: 401 })))
    await told(uploadGameSave(game, save))
    await vi.waitFor(() => expect(login).toHaveBeenCalledWith('Unauthorized'))
  })
})
