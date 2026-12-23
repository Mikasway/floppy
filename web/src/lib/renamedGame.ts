import type { GameRow } from '@/api/client'

/**
 * The game just renamed, found by its file: the console keeps the extension, unless the new
 * name already has one it knows. Nothing when the list does not tell for sure.
 */
export function renamedGame(games: GameRow[], oldRom: string, newName: string): GameRow | undefined {
  const extension = oldRom.slice(oldRom.lastIndexOf('.'))
  const found = games.filter((g) => g.rom === newName || g.rom === newName + extension)
  return found.length === 1 ? found[0] : undefined
}
