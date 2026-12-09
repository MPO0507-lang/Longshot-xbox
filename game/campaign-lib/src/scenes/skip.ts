// The player's skip of a scene, the game's own way: the game's skip prompt (its UIEventSkipScreen, the guide its
// cutscenes show) over the scene while it plays, and the game's own skip input answering it. Longshot's
// `game.skipPrompt()` makes it (the framework's hook); a build without it plays scenes unskippable. The scenes
// submod is written against this interface alone; its tests press the game's buttons over the fake game's prompt.

/** An event as Longshot's are: listened to with `on`, a subscription to take off. */
export type SkipEvent = { on(listener: () => void): { off(): void } };

/** The game's skip prompt over a scene: `skipped` once the player skips it with the game's input; `close` takes the
 *  prompt away (the scene over, played or skipped). */
export type SkipPrompt = {
  readonly skipped: SkipEvent;
  close(): void;
};

/** Opens the prompt as a scene starts; null where the game cannot show it (a build without the hook). */
export type OpenSkipPrompt = () => SkipPrompt | null;

/** The hook as a build of Longshot gives it, read from its `longshot/game` module: null when the build has none, or
 *  says it cannot show it (`has`: longshot's feature check, `has("game.skipPrompt")`). */
export function skipPromptOf(game: object, has: (feature: string) => boolean): OpenSkipPrompt | null {
  const open = (game as { skipPrompt?: unknown }).skipPrompt;
  if (typeof open !== "function") return null;
  try {
    if (!has("game.skipPrompt")) return null;
  } catch {
    return null; // (a build that does not know the feature's name)
  }
  return () => (open as () => SkipPrompt | null)();
}

