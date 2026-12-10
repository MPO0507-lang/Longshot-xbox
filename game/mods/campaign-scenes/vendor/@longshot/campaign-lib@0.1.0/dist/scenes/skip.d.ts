/** An event as Longshot's are: listened to with `on`, a subscription to take off. */
export type SkipEvent = {
    on(listener: () => void): {
        off(): void;
    };
};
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
export declare function skipPromptOf(game: object, has: (feature: string) => boolean): OpenSkipPrompt | null;
