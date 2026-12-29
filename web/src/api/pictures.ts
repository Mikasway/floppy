import { askGame, type GameRef } from '@/api/client'
import { ConsoleRefusal } from '@/api/refusal'

/** A picture as the console knows it. `source` and `region` are null when nothing says them. */
export interface Picture {
  id: string
  source: string | null
  /** Codes, `us,eu` for two. */
  region: string | null
}

export interface Pictures {
  current: Picture | null
  /** Those another took the place of, the newest first. */
  previous: Picture[]
  sources: string[]
}

export async function readPictures(game: GameRef): Promise<Pictures> {
  return (await askGame(game, '/pictures')).json()
}

/** The picture one source has, not put on the game yet. Null when it has none. */
export async function findPicture(game: GameRef, source: string): Promise<Picture | null> {
  try {
    return await (await askGame(game, '/pictures', { find: source }, { method: 'POST' })).json()
  } catch (e) {
    if (e instanceof ConsoleRefusal && e.status === 404) return null
    throw e
  }
}

/** The game's cart as it would be with that picture. */
export async function pictureBlob(game: GameRef, id: string): Promise<string> {
  return URL.createObjectURL(await (await askGame(game, '/pictures', { see: id })).blob())
}

export async function usePicture(game: GameRef, id: string): Promise<void> {
  await askGame(game, '/pictures', { use: id }, { method: 'POST' })
}
