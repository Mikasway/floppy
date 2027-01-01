import { afterEach, describe, expect, it } from 'vitest'
import { UploadError } from '@/api/upload'
import { i18n, pageLanguage } from '@/i18n'
import en from '@/i18n/en'
import fr from '@/i18n/fr'
import { formatRelativeTime, formatSize } from '@/lib/format'
import { uploadErrorText } from '@/lib/uploadError'

i18n.global.locale.value = 'en'
const french = () => { i18n.global.locale.value = 'fr' }
afterEach(() => { i18n.global.locale.value = 'en' })

function flat(texts: object, path = ''): [string, string][] {
  return Object.entries(texts).flatMap(([k, v]) => (typeof v === 'string' ? [[path + k, v] as [string, string]] : flat(v, `${path}${k}.`)))
}
const holes = (text: string) => [...new Set(text.match(/\{\w+\}/g))].sort()

describe('page language', () => {
  it('follows the first language of the browser, English by default', () => {
    expect(pageLanguage(['fr-CA', 'en'])).toBe('fr')
    expect(pageLanguage(['FR'])).toBe('fr')
    expect(pageLanguage(['de', 'fr'])).toBe('en')
    expect(pageLanguage(['fry'])).toBe('en')
    expect(pageLanguage([])).toBe('en')
  })

  it('has every text, with the same holes and plurals', () => {
    const french = new Map(flat(fr))
    expect([...french.keys()].sort()).toEqual(flat(en).map(([k]) => k).sort())
    for (const [key, text] of flat(en)) {
      expect(holes(french.get(key)!), key).toEqual(holes(text))
      expect(french.get(key)!.split(' | ').length, key).toBe(text.split(' | ').length)
    }
  })

  it('says vous to the player in French, never tu', () => {
    const tu = /(^|[^\p{L}])(tu|ton|ta|tes|toi|t['’]\p{L}+|choisis|maintiens|(?<=^|[.:] )(retrouve|vérifie|sélectionne|place))(?!\p{L})/iu
    expect(flat(fr).filter(([, text]) => tu.test(text))).toEqual([])
  })

  it('writes sizes and ages in both languages', () => {
    const age = Date.now() - 3 * 3_600_000
    expect([formatSize(1536), formatSize(0), formatRelativeTime(age)]).toEqual(['1.5 KB', '', '3h ago'])
    french()
    expect([formatSize(1536), formatRelativeTime(age)]).toEqual(['1,5\u00a0Ko', 'il y a 3\u00a0h'])
  })

  it('says in French what the console refuses in English', () => {
    french()
    const said = (why: string) => uploadErrorText(new UploadError('refused', why), 'Échec')
    expect(said('the card is read-only')).toBe('Échec\u00a0: la carte est en lecture seule')
    expect(said('"a?.gba" has a character the card cannot store')).toBe('Échec\u00a0: «\u00a0a?.gba\u00a0» contient un caractère impossible sur la carte')
    expect(said('game not found')).toContain('jeu introuvable')
    expect(said('something new')).toBe('Échec')
  })
})
