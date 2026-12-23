import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { buildPath, createFolder, deleteFile, fileBlob, listFiles } from '@/api/client'
import { uploadFiles } from '@/api/upload'
import { i18n } from '@/i18n'
import { uploadErrorText } from '@/lib/uploadError'
import BrowseView from '@/views/BrowseView.vue'
import { mountPage } from './mountPage'

/** The addresses asked, as the browser sends them: it takes `..` for the folder above. */
let asked: string[]

beforeEach(() => {
  i18n.global.locale.value = 'fr'
  asked = []
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    asked.push(new URL(url, 'http://console').pathname)
    return new Response(JSON.stringify({ path: '', entries: [{ name: 'a.txt', type: 'file', size: 1 }], volumes: [] }))
  }))
})
afterEach(() => { vi.unstubAllGlobals() })

describe('the address of a folder', () => {
  it.each(['..', '.', 'a/b', '../x', 'a\\b'])('is never asked with a part that leads elsewhere: "%s"', async (part) => {
    const refused = { status: 404, message: 'not found' }
    await expect(listFiles('saves', 'GBA', part)).rejects.toMatchObject(refused)
    await expect(listFiles('saves', part)).rejects.toMatchObject(refused)
    await expect(listFiles(part)).rejects.toMatchObject(refused)
    await expect(deleteFile('saves', 'GBA', part, 'a.txt')).rejects.toMatchObject(refused)
    await expect(fileBlob('saves', 'GBA', part, 'a.txt')).rejects.toMatchObject(refused)
    await expect(uploadFiles('saves', ['GBA', part], [new File(['x'], 'a.txt')]).promise).rejects.toMatchObject(refused)
    expect(asked).toEqual([])
  })

  it('keeps the names that only look like it', () => {
    expect(buildPath('fs', 'card', '...', '..a', 'a..b', '%2e%2e', undefined, 'Été #1')).toBe('/api/fs/card/.../..a/a..b/%252e%252e/%C3%89t%C3%A9%20%231')
  })

  it.each([
    ['Action/RPG', '« Action/RPG » contient un caractère impossible sur la carte'],
    ['a\\b', '« a\\b » contient un caractère impossible sur la carte'],
    ['..', '« .. » se termine par un espace ou un point, impossible sur la carte'],
  ])('a new folder typed as "%s" is refused for its name', async (name, why) => {
    const e = await createFolder('fs', 'card', name).catch((x: unknown) => x)
    expect(uploadErrorText(e, 'Échec').replace(/\u00a0/g, ' ')).toBe(`Échec : ${why}`)
    expect(asked).toEqual([])
  })

  it('from a link that leads elsewhere, says there is no such folder and shows none', async () => {
    const routes = [{ path: '/browse/:resource/:tag?', name: 'browse', component: { template: '<i />' } }]
    const page = await mountPage(BrowseView, routes, '/browse/saves/GBA?path=../../fs/card')
    expect(asked.filter((a) => a !== '/api/fs')).toEqual([])
    expect(page.inside().entries).toEqual([])
    expect(page.inside().loadError).toContain('introuvable sur la carte')
    page.close()
  })
})
