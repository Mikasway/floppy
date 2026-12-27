import { ref } from 'vue'
import { accepted, ConsoleRefusal } from '@/api/refusal'

export interface FileEntry {
  name: string
  type: 'file' | 'dir'
  size: number
}

export interface ListResponse {
  path: string
  entries: FileEntry[]
}

const token = ref('')
const authenticated = ref(false)

/** The console refused the PIN: a wrong one, or any new one after too many wrong ones. */
export type Refusal = 'Unauthorized' | 'Locked'

export function refusalOf(e: unknown): Refusal | null {
  const why = e instanceof Error ? e.message : ''
  return why === 'Unauthorized' || why === 'Locked' ? why : null
}

let onUnauthorized: ((why: Refusal) => void) | null = null
let onConnectionError: (() => void) | null = null

export function setUnauthorizedHandler(handler: (why: Refusal) => void) {
  onUnauthorized = handler
}

export function setConnectionErrorHandler(handler: () => void) {
  onConnectionError = handler
}

export const BASIC_USER = 'slot'
export const PIN_KEY = 'slot_pin'

export function setCredentials(pin: string) {
  token.value = btoa(`${BASIC_USER}:${pin}`)
  authenticated.value = true
  localStorage.setItem(PIN_KEY, pin)
}

export function restoreCredentials(): boolean {
  const pin = localStorage.getItem(PIN_KEY)
  if (!pin) return false
  setCredentials(pin)
  return true
}

export function isAuthenticated() {
  return authenticated.value
}

export function clearCredentials() {
  token.value = ''
  authenticated.value = false
  localStorage.removeItem(PIN_KEY)
}

/** Stops using the PIN without forgetting it: the console could not say whether it is still the right one. */
export function setAsideCredentials() {
  token.value = ''
  authenticated.value = false
}

/** A part of an address the browser or the console would take for another folder. No name on the card is like it. */
const leadsElsewhere = (part: string) => part === '.' || part === '..' || /[/\\]/.test(part)

/** Throws, as when the console finds nothing there, for a part that leads elsewhere: it may come from a link. */
export function buildPath(resource: string, ...segments: (string | undefined)[]): string {
  const parts = [resource, ...segments.filter((p) => p !== undefined && p !== '') as string[]]
  if (parts.some(leadsElsewhere)) throw new ConsoleRefusal(404, 'not found')
  const encoded = parts.map(encodeURIComponent)
  return `/api/${encoded.join('/')}`
}

export function authHeaders(): Record<string, string> {
  return token.value ? { Authorization: `Basic ${token.value}` } : {}
}

export async function request(path: string, init?: RequestInit, quiet = false): Promise<Response> {
  let res: Response
  try {
    const headers = { ...(init?.headers as Record<string, string> | undefined), ...authHeaders() }
    res = await fetch(path, { ...init, headers })
  } catch {
    if (!quiet) onConnectionError?.()
    throw new Error('ConnectionError')
  }
  checkPin(res.status)
  return res
}

/** Throws a `Refusal`, and leaves for the login page, when the console refused the PIN. */
export function checkPin(status: number) {
  if (status !== 401 && status !== 429) return
  const why = status === 429 ? 'Locked' : 'Unauthorized'
  clearCredentials()
  onUnauthorized?.(why)
  throw new Error(why)
}

let checkingSession = false

export async function checkSession(): Promise<void> {
  if (!authenticated.value || checkingSession) return
  checkingSession = true
  try {
    await request('/api/tags', undefined, true)
  } catch {
  } finally {
    checkingSession = false
  }
}

export async function getTags(): Promise<string[]> {
  const res = await request('/api/tags')
  if (!res.ok) throw new Error(`getTags ${res.status}`)
  return (await res.json()).tags
}

export interface GameRow {
  id: number
  rom: string
  displayName: string
  sortKey: string
  path: string
  hasArt: boolean
  hasAbout: boolean
  cartUrl: string
  savesCount: number
  statesCount: number
  guidesCount: number
}

export interface PlatformGames {
  platform: string
  displayName: string
  games: GameRow[]
}

export interface GameDetail extends GameRow {
  platform: string
  platformDisplayName: string
  size: number
  modified: number
}

export async function getGames(tag: string): Promise<PlatformGames> {
  const res = await accepted(await request(`/api/games/${encodeURIComponent(tag)}`))
  return res.json()
}

/**
 * A game as the console finds it: by its place in the list, which moves when a game is added,
 * renamed or deleted. The file name goes with every ask, so that the console refuses when
 * another game took the place.
 */
export interface GameRef {
  tag: string
  id: number
  rom: string
}

/** Without `rom`, whichever game is at that place: only to open a page from its address. */
export async function getGame(tag: string, id: number, rom?: string): Promise<GameDetail> {
  if (rom !== undefined) return (await askGame({ tag, id, rom })).json()
  return (await accepted(await request(`/api/games/${encodeURIComponent(tag)}/${id}`))).json()
}

export function gamePath({ tag, id, rom }: GameRef, what = '', query: Record<string, string> = {}): string {
  const asked = Object.entries({ ...query, rom }).map(([key, value]) => `${key}=${encodeURIComponent(value)}`)
  return `/api/games/${encodeURIComponent(tag)}/${id}${what}?${asked.join('&')}`
}

/** The picture of a game. Its address, given by the console, already ends with a query. */
export function cartPath(game: Pick<GameRow, 'cartUrl' | 'rom'>): string {
  return `${game.cartUrl}&rom=${encodeURIComponent(game.rom)}`
}

export function askGame(game: GameRef, what = '', query: Record<string, string> = {}, init?: RequestInit): Promise<Response> {
  return keepGame(game, request(gamePath(game, what, query), init).then(accepted))
}

async function keepGame<T>(game: GameRef, asked: Promise<T>): Promise<T> {
  try {
    return await asked
  } catch (e) {
    if (e instanceof ConsoleRefusal) checkGame(game, e.status, e.message)
    throw e
  }
}

/** Throws a `StaleListError`, and leaves the page of the game, when another one took its place. */
export function checkGame(game: GameRef, status: number, said: string) {
  if (status !== 409 || said !== 'the game at that id has changed') return
  onStaleList?.(game)
  throw new StaleListError()
}

let onStaleList: ((game: GameRef) => void) | undefined

export function setStaleListHandler(handler: (game: GameRef) => void) {
  onStaleList = handler
}

export interface GameFile {
  name: string
  size: number
  modified: number
}

export interface GameRomFile {
  name: string
  path: string
  size: number
  modified: number
}

export class StaleListError extends Error {
  constructor() {
    super('StaleList')
  }
}

export async function imageBlob(path: string, signal: AbortSignal): Promise<string | null> {
  const res = await request(path, { signal }, true)
  if (!res.ok) return null
  return URL.createObjectURL(await res.blob())
}

export async function resourceFileBlob(resource: string, tag: string, name: string): Promise<string | null> {
  const res = await request(buildPath(resource, tag, name))
  if (!res.ok) return null
  return URL.createObjectURL(await res.blob())
}

export async function fileBlob(resource: string, ...segments: string[]): Promise<{ url: string; type: string }> {
  const res = await request(buildPath(resource, ...segments))
  if (!res.ok) throw new Error(`fileBlob ${res.status}`)
  const blob = await res.blob()
  return { url: URL.createObjectURL(blob), type: blob.type }
}

export async function fetchGameArt(game: GameRef): Promise<boolean> {
  try {
    await askGame(game, '/fetch-label', {}, { method: 'POST' })
    return true
  } catch (e) {
    if (e instanceof ConsoleRefusal && e.status === 404) return false
    throw e
  }
}

export async function deleteGameArt(game: GameRef): Promise<void> {
  await askGame(game, '/art', {}, { method: 'DELETE' })
}

export async function listGameRoms(game: GameRef): Promise<GameRomFile[]> {
  return (await (await askGame(game, '/roms')).json()).files
}

export async function downloadGameRomFile(game: GameRef, path: string, filename: string): Promise<void> {
  await keepGame(game, downloadFile(gamePath(game, '/rom', { file: path }), filename))
}

export async function deleteGame(game: GameRef, purge: boolean): Promise<void> {
  await askGame(game, '', purge ? { purge: 'true' } : {}, { method: 'DELETE' })
}

export async function renameGame(game: GameRef, name: string): Promise<void> {
  await askGame(game, '/rename', { name }, { method: 'POST' })
}

export async function listGameSaves(game: GameRef): Promise<GameFile[]> {
  return (await (await askGame(game, '/saves')).json()).files
}

export async function downloadGameSave(game: GameRef, name: string): Promise<void> {
  await keepGame(game, downloadFile(gamePath(game, '/saves', { file: name }), name))
}

export async function deleteGameSave(game: GameRef, name: string): Promise<void> {
  await askGame(game, '/saves', { file: name }, { method: 'DELETE' })
}

export async function listGameGuides(game: GameRef): Promise<GameFile[]> {
  return (await (await askGame(game, '/guides')).json()).files
}

export async function downloadGameGuide(game: GameRef, name: string): Promise<void> {
  await keepGame(game, downloadFile(gamePath(game, '/guides', { file: name }), name))
}

export async function gameGuideText(game: GameRef, name: string): Promise<string> {
  return (await askGame(game, '/guides', { file: name })).text()
}

export async function deleteGameGuide(game: GameRef, name: string): Promise<void> {
  await askGame(game, '/guides', { file: name }, { method: 'DELETE' })
}

export interface StateEntry {
  stamp: string
  size: number
  /** The player protected it on the console, which refuses to delete it. */
  protected: boolean
}

export interface CoreStates {
  id: string
  core: string
  resume: boolean
  states: StateEntry[]
}

export async function listGameStates(game: GameRef): Promise<CoreStates[]> {
  return (await (await askGame(game, '/states')).json()).cores
}

function statePath(core: string, stamp: string): string {
  return `/states/${encodeURIComponent(core)}/${encodeURIComponent(stamp)}`
}

export async function gameStateThumbBlob(game: GameRef, core: string, stamp: string): Promise<string | null> {
  try {
    return URL.createObjectURL(await (await askGame(game, `${statePath(core, stamp)}/thumb`)).blob())
  } catch (e) {
    if (e instanceof ConsoleRefusal) return null
    throw e
  }
}

export async function downloadGameState(game: GameRef, core: string, stamp: string, filename: string): Promise<void> {
  await keepGame(game, downloadFile(gamePath(game, statePath(core, stamp)), filename))
}

export async function deleteGameState(game: GameRef, core: string, stamp: string): Promise<void> {
  await askGame(game, statePath(core, stamp), {}, { method: 'DELETE' })
}

/** What a save or a state was before something took its place, kept by the console. */
export interface GameCopy {
  id: string
  kind: 'save' | 'state'
  /** What took its place. The console may know more of them than the page. */
  origin: string
  file: string
  /** In seconds. */
  time: number
  size: number
  /** For a state, the name of its core and its date or `resume`. */
  core?: string
  stamp?: string
}

/** `complete` is false when the console could not read them all. */
export async function listGameCopies(game: GameRef): Promise<{ copies: GameCopy[]; complete: boolean }> {
  return (await askGame(game, '/copies')).json()
}

/** `changed` is false when the copy was already what the game has. `resumeCores` had their resume state set aside. */
export async function giveBackCopy(game: GameRef, id: string): Promise<{ changed: boolean; resumeCores: string[] }> {
  return (await askGame(game, '/copies', { id }, { method: 'POST' })).json()
}

export async function listFiles(resource: string, ...subpath: (string | undefined)[]): Promise<ListResponse> {
  const res = await accepted(await request(buildPath(resource, ...subpath)))
  return res.json()
}

export async function createFolder(resource: string, ...subpath: (string | undefined)[]): Promise<{ ok: boolean }> {
  // A name the user typed, not a place that is missing: said as the console does.
  const name = subpath[subpath.length - 1] ?? ''
  if (leadsElsewhere(name)) {
    const why = /[/\\]/.test(name) ? 'has a character' : 'ends with a space or dot, which'
    throw new ConsoleRefusal(400, `"${name}" ${why} the card cannot store`)
  }
  const res = await accepted(await request(buildPath(resource, ...subpath), { method: 'PUT' }))
  return res.json()
}

export async function moveFile(resource: string, fromSegments: string[], to: string): Promise<{ ok: boolean }> {
  const res = await accepted(await request(buildPath(resource, ...fromSegments), {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ to }),
  }))
  return res.json()
}

export async function downloadToDisk(resource: string, segments: string[], filename: string): Promise<void> {
  await downloadFile(buildPath(resource, ...segments), filename)
}

/** The report of the console, already without its secrets. Quiet: the page that asks says why it failed. */
export async function downloadDiagnostic(): Promise<void> {
  await downloadFile('/api/diagnostic', 'floppy-diagnostic.txt', true)
}

export async function downloadFile(path: string, filename: string, quiet = false): Promise<void> {
  const res = await accepted(await request(path, undefined, quiet))
  saveBlob(await res.blob(), filename)
}

export function saveBlob(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  document.body.appendChild(a)
  a.click()
  a.remove()
  URL.revokeObjectURL(url)
}

export async function deleteFile(resource: string, ...subpath: (string | undefined)[]): Promise<{ ok: boolean }> {
  const res = await accepted(await request(buildPath(resource, ...subpath), { method: 'DELETE' }))
  return res.json()
}

export interface Volume {
  id: string
  label: string
  totalBytes: number
  freeBytes: number
}

export async function listVolumes(quiet = false): Promise<Volume[]> {
  const res = await accepted(await request('/api/fs', undefined, quiet))
  const data = await res.json()
  return data.volumes
}
