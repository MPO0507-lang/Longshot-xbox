// The runtime's read of the campaign's data: every JSON file of the folders at once (files.text settles at a later
// frame, so one by one would hold the entry a frame a file), then each system reads them through `read(file)`.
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
