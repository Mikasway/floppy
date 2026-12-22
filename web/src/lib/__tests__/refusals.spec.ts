import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'
import * as client from '@/api/client'
import { ConsoleRefusal } from '@/api/refusal'
import { i18n } from '@/i18n'
import { formatRoom } from '@/lib/format'
import { loginStart } from '@/lib/loginStart'
import { uploadErrorText } from '@/lib/uploadError'

i18n.global.locale.value = 'en'
const french = () => { i18n.global.locale.value = 'fr' }
afterEach(() => {
  i18n.global.locale.value = 'en'
  vi.unstubAllGlobals()
})

const src = (...parts: string[]) => readFileSync(resolve(__dirname, '../..', ...parts), 'utf8')

function consoleAnswers(status: number, body: unknown) {
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify(body), { status })))
}

describe('a change the console refuses', () => {
  const changes: [string, () => Promise<unknown>][] = [
    ['move', () => client.moveFile('fs', ['card', 'a.txt'], 'Docs/a.txt')],
    ['new folder', () => client.createFolder('fs', 'card', 'Docs')],
    ['delete', () => client.deleteFile('fs', 'card', 'a.txt')],
  ]

  it.each(changes)('is not taken for done: %s', async (_, change) => {
    consoleAnswers(409, { error: 'destination already exists' })
    const e = await change().catch((x: unknown) => x)
    expect(e).toBeInstanceOf(ConsoleRefusal)
    expect((e as ConsoleRefusal).status).toBe(409)
    expect((e as ConsoleRefusal).message).toBe('destination already exists')
  })

  it.each(changes)('goes through when the console accepts: %s', async (_, change) => {
    consoleAnswers(200, { ok: true })
    expect(await change()).toEqual({ ok: true })
  })

  it('is refused even when the console gives no reason the page can read', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('<html>', { status: 500 })))
    const e = await client.deleteFile('fs', 'card', 'a.txt').catch((x: unknown) => x)
    expect(e).toBeInstanceOf(ConsoleRefusal)
    expect(uploadErrorText(e, 'Delete failed')).toBe('Delete failed')
  })

  it('is told with its reason, in the language of the page', () => {
    const said = (why: string) => uploadErrorText(new ConsoleRefusal(400, why), 'Échec')
    expect(uploadErrorText(new ConsoleRefusal(409, 'destination already exists'), 'Move failed')).toBe('Move failed: destination already exists')
    french()
    expect(said('destination already exists')).toBe('Échec\u00a0: ce nom est déjà pris à cet endroit')
    expect(said('"a?" has a character the card cannot store')).toBe('Échec\u00a0: «\u00a0a?\u00a0» contient un caractère impossible sur la carte')
    expect(said("top-level folders can't be deleted")).toBe('Échec\u00a0: ce dossier ne peut pas être supprimé')
  })

  it('does not repeat a console that only says it failed', () => {
    expect(uploadErrorText(new ConsoleRefusal(500, 'delete failed'), 'Delete failed')).toBe('Delete failed')
    french()
    expect(uploadErrorText(new ConsoleRefusal(500, 'move failed'), 'Échec du déplacement')).toBe('Échec du déplacement')
  })

  it('is shown by every page that asks for one', () => {
    const browse = src('views/BrowseView.vue')
    for (const failed of ['fileSlot.deleteFailed', 'fileSlot.downloadFailed', 'browse.moveFailed', 'browse.renameFailed', 'browse.newFolderFailed']) {
      expect(browse, failed).toContain(`uploadErrorText(e, t('${failed}'))`)
    }
    expect(src('components/platform/ResourceTab.vue').match(/uploadErrorText\(e, t\('platform\.deleteFailed'\)\)/g)).toHaveLength(2)
  })
})

describe('room on the card', () => {
  it('is written even when there is none left', () => {
    expect(formatRoom(0)).toBe('0 B')
    expect(formatRoom(1536)).toBe('1.5 KB')
    french()
    expect(formatRoom(0)).toBe('0\u00a0o')
  })

  it('is written that way wherever the page tells it', () => {
    expect(src('views/FileManagerView.vue')).toContain('free: formatRoom(v.freeBytes)')
    expect(src('components/FreeSpace.vue')).toContain('formatRoom(free)')
  })
})

describe('a PIN that comes in the address', () => {
  it('is shown, never sent on its own', () => {
    expect(loginStart('?pin=4821', null)).toEqual({ kept: null, offered: '4821' })
  })

  it('does not take the place of the PIN this device already got in with', () => {
    expect(loginStart('?pin=0000', '7391')).toEqual({ kept: '7391', offered: '0000' })
  })

  it('is left out when it is not a whole PIN', () => {
    expect(loginStart('?pin=48', null)).toEqual({ kept: null, offered: null })
    expect(loginStart('', null)).toEqual({ kept: null, offered: null })
    expect(loginStart('?pin=', '12')).toEqual({ kept: null, offered: null })
  })

  it('waits on the login page for the user to send it', () => {
    const login = src('views/LoginView.vue')
    expect(login).toContain('loginStart(window.location.search, localStorage.getItem(PIN_KEY))')
    expect(login).not.toContain('pinFromSearch')
    // The only PIN sent when the page opens is the kept one.
    expect(login.match(/connect\(true\)/g)).toHaveLength(1)
    expect(login).toContain('if (start.kept)')
    expect(login).toContain('@click="connect()"')
  })
})
