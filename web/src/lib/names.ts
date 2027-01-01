/** The game's file without its extension. The console may show another name (Neo Geo sets). */
export function fileStem(rom: string): string {
  return rom.replace(/(?<=.)\.[^.]*$/, '')
}

/** Whether a game is found by `text`, in lower case: by the name shown or by its file's. */
export function isNamed(game: { displayName: string; rom: string }, text: string): boolean {
  return [game.displayName, fileStem(game.rom)].some(name => name.toLowerCase().includes(text))
}

export function bareTitle(name: string): string {
  return name.replace(/\s*[([][^)\]]*[)\]]/g, '').trim() || name
}

export function shownTitles(names: string[]): Map<string, string> {
  const uses = new Map<string, number>()
  for (const name of names) {
    const bare = bareTitle(name)
    uses.set(bare, (uses.get(bare) ?? 0) + 1)
  }
  return new Map(names.map(name => {
    const bare = bareTitle(name)
    return [name, uses.get(bare) === 1 ? bare : name]
  }))
}
