import files from "./files.js";
export async function loadData(dirs) {
    const all = dirs.flatMap((d) => files.list(d).filter((f) => f.endsWith(".json")));
    const texts = new Map(await Promise.all(all.map(async (f) => [f, await files.text(f)])));
    return (file) => {
        const t = texts.get(file);
        if (t === undefined)
            throw new Error(`${file}: not read (its folder is not one of loadData's)`);
        return t;
    };
}
