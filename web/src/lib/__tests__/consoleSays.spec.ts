import { readdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { reasonKey, SAID } from '@/lib/consoleReason'

/**
 * The console gives its reasons in English sentences, and the page knows them by their exact
 * words. These tests read the sentences in the server itself: one that changes there, or a new
 * one, fails here until the page knows what to do with it.
 */
const SERVER = resolve(__dirname, '../../../../crates/slot/src/server')

const TEXT = '"((?:[^"\\\\]|\\\\.)*)"'
const REFUSAL = new RegExp(`(?:Refused::new|Reply::error)\\(\\s*\\d+,\\s*(?:format!\\(\\s*)?${TEXT}`, 'g')
/** An answer put together by hand. */
const BY_HAND = new RegExp(`"error":\\s*${TEXT}`, 'g')
const NAME_REFUSAL = new RegExp(`\\bbad\\(${TEXT}\\)`, 'g')
/** Passes on a reason written elsewhere. */
const PASSED_ON = 'Reply::error(r.status, &r.message)'
/** Put together from a name and one of the `bad(...)` reasons. */
const NAME_TEMPLATE = '{name:?} {why}'

function serverCode(): string {
  return readdirSync(SERVER)
    .filter(f => f.endsWith('.rs'))
    // Its own tests refuse nothing to the page.
    .map(f => readFileSync(resolve(SERVER, f), 'utf8').split(/^#\[cfg\(test\)\]\r?\nmod /m)[0]!)
    .join('\n')
}

/** What the server can say, with `"{name}"` where it quotes a name. */
function sentences(code: string): string[] {
  const plain = [...code.matchAll(REFUSAL), ...code.matchAll(BY_HAND)].map(m => m[1]!).filter(s => s !== NAME_TEMPLATE)
  const named = [...code.matchAll(NAME_REFUSAL)].map(m => `{name:?} ${m[1]!}`)
  const all = [...plain, ...named].map(s => s.replace(/\\(.)/g, '$1').replace(/\{\w+:\?\}/g, '"{name}"'))
  return [...new Set(all)].sort()
}

/** A sentence as the page receives it. */
const heard = (sentence: string) => sentence.replace('{name}', 'a?.gba').replace(/\{\w*\}/g, 'x')

/**
 * Sentences the page does not show, each for a reason. A new sentence of the server belongs
 * here only if the page has nothing to add to "this failed": the page never shows them, and says
 * what failed without a reason. One worth telling needs its key in `SAID` and its words in both languages.
 */
const NOT_SHOWN = [
  // The page goes by the status of the answer, and says it in its own words.
  'unauthorized',
  'too many wrong PINs',
  'upload interrupted',
  'this file is already being sent',
  'the upload goes on from another point',
  'the game at that id has changed',
  'no label found',
  'art server unavailable',
  'cart not rendered',
  // Themes translate the HTTP status into the action the player can take.
  'themes unavailable',
  'frame too large',
  'expected PNG',
  'invalid PNG',
  'invalid frame dimensions',
  // The page checks the file before sending it.
  'image too large',
  'file too large',
  'saves are .sav or .srm',
  'guides are .txt',
  'name needs an extension',
  // Games: the page says which change failed, without the reason. Not silent, but not told.
  'rename failed',
  'rename failed: {e}',
  'platform not found',
  // The console only says that it failed, which the page says already.
  'delete failed',
  'move failed',
  'mkdir failed',
  // Requests the page does not make, or only with a name no card would take.
  'bad request',
  'method not allowed',
  'path required',
  'unknown volume',
  "missing 'to' field",
  'chunked upload not supported',
  'multipart upload required',
  'no file in upload',
  'upload failed',
  'name param required',
  'file param required',
  'rom param required',
  'id param required',
  '{key} param required',
  'the size of the file is required',
  'the size sent is not the size announced',
  'unknown core',
  'bad state stamp',
  'cart render failed',
  // Several games at once: the page only sends what the console takes, and says that it failed.
  'body too large',
  'expected application/json',
  'games required',
  'incomplete body',
  'invalid action',
  'invalid number of games',
  'invalid request',
]

describe('what the console says when it refuses', () => {
  const code = serverCode()
  const said = sentences(code)

  it('is read whole from the server', () => {
    const calls = (code.match(/(?:Refused::new|Reply::error)\(/g) ?? []).length
    const read = [...code.matchAll(REFUSAL)].length + code.split(PASSED_ON).length - 1
    expect(read, 'a refusal of the server is written in a way this test cannot read').toBe(calls)
    expect(said.length).toBeGreaterThan(40)
    expect(code).not.toContain('#[cfg(test)]\nmod ')
    expect(code).toContain('fn rename(&self')
    expect(said).toContain('forbidden')
    expect(said).toContain('"{name}" has a character the card cannot store')
  })

  it('is known to the page, sentence by sentence', () => {
    const unknown = said.filter(s => !reasonKey(heard(s)) && !NOT_SHOWN.includes(s))
    expect(unknown, 'the server says this and the page does not know it').toEqual([])
  })

  it('is still said by the server, for every sentence the page knows', () => {
    const gone = [...Object.values(SAID), ...NOT_SHOWN].filter(s => !said.includes(s))
    expect(gone, 'the page waits for this and the server no longer says it').toEqual([])
  })

  it('keeps the name the console quotes', () => {
    expect(reasonKey('"a?.gba" starts with a dot')).toEqual({ key: 'startsWithDot', name: 'a?.gba' })
    expect(reasonKey('forbidden')).toEqual({ key: 'forbidden', name: '' })
    expect(reasonKey('Pokemon.gba already exists')).toEqual({ key: 'nameTaken', name: 'Pokemon.gba' })
    expect(reasonKey('destination already exists')).toEqual({ key: 'taken', name: '' })
    expect(reasonKey('something new')).toBeNull()
  })

  it('knows a card nothing can be written to by the number of the system', () => {
    expect(reasonKey('rename failed: Read-only file system (os error 30)')).toEqual({ key: 'readOnly', name: '' })
    expect(reasonKey('rename failed: Input/output error (os error 5)')).toBeNull()
  })
})
