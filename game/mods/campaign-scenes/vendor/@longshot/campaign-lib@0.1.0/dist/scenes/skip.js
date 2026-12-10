export function skipPromptOf(game, has) {
    const open = game.skipPrompt;
    if (typeof open !== "function")
        return null;
    try {
        if (!has("game.skipPrompt"))
            return null;
    }
    catch {
        return null;
    }
    return () => open();
}
