"""A map of every lifted game function and every native rewrite: which functions are rewritten on main, which an open
pull request rewrites, which someone has claimed, and the busiest ones nobody has yet (README.md beside this file).

    python -I scripts/function_map/update_map.py [--work DIR] [--out DIR] [--no-forge] [--add-targets N]
    python -I scripts/function_map/update_map.py --demo --out DIR     (synthetic data: no build, no forge)

It writes map.json, map.data.js, map.html and REPORT.md to --out (default: the development folder's function-map/,
`dev.py paths home`). LOCAL ONLY: what it writes holds the game's function addresses, sizes and names, made from a
build of the game; never commit, upload or post it. --demo writes made-up data of the same shape, which may be shown.
Sources: the build's work folder (gen/functions.txt, image/), this checkout's --ref (game/sites/sites.toml, host/,
assets/profiles/guest.profile.xz), the forge's open pull requests (../Tooling/scripts/forge.py), and claims.json in --out.
"""
import argparse, bisect, collections, json, lzma, re, subprocess, sys, time, tomllib
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent
GIT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent))
from devtools import common  # noqa: E402

PY = sys.executable
FORGE = GIT.parent / "Tooling/scripts/forge.py"
REPO = "MagicBeanDev/Longshot"
REF = "origin/main"
CLAIMS_HELP = ("Hand-edited claims; they override update_map.py's automatic data. Key: a function (f_80029240, 0x80029240 "
               "or 80029240; any address inside a function counts as that function) or a range 'f_81b00000-f_81c00000' "
               "(every function whose entry is in it, end excluded). status: done | pr | claimed | target | unclaimed "
               "(target: a next target nobody has yet, still counted as open; --add-targets N adds the busiest). "
               "Optional: dev, pr (number), switch, note. Run update_map.py again after editing. Keys starting with _ are ignored.")

# Merged native work found on main, by site-name prefix (sites.toml) -> switch, dev, PR. A PR the map once saw open is
# credited by itself when its sites reach main (cache/prs.json); add a row here only for work merged before that.
MAIN_SITES = {
    "cloth.": ("HOS_NATIVE_CLOTH", "snaildev99", 2036),
    "occ.": ("HOS_NATIVE_OCC_RASTER", "siantm", 2903),
    "zstd.stream": ("HOS_NATIVE_ZSTD", "GummiNaomi", 1402),
    "zstd.frames": ("HOS_NATIVE_ZSTD_FRAMES", "klimovich008", 155),
}
SYNC_FAST = ("HOS_NATIVE_SYNC_FAST", "klimovich008", 3750)  # HLE'd nn::os sync objects
SYNC_RE = re.compile(r"Mutex|ConditionVariable|Event|Semaphore|ReaderWriterLock|ReadLock|WriteLock")
PR_QUERIES = ["perf(native)", "HOS_NATIVE", "natively", "native kernel"]

FEATS = ["fp", "sync", "icall", "calls", "svc", "fpctl", "callers"]
KINDS = ["rendering", "animation", "physics/collision", "AI/actors", "gameplay", "effects/particles", "audio",
         "UI/text", "maths", "OS/system", "network/online", "video/movie", "input", "unknown"]
# Keyword per kind over the strings a function uses (lower case); order breaks ties (specific first).
KW = [
    ("effects/particles", r"vfx|ptcl|particle|emitter|effect|explosion"),
    ("physics/collision", r"hknp|hkcd|hcl[a-z]|/physics/|/cloth/|/geometry/|rigidbody|collision|collide|contact|raycast|constraint|shape type|broadphase|cloth|hkp[a-z]"),
    ("animation", r"hka[a-z]|/animation/|anim|skeleton|\bbone|pose|motion|\.ain\b|skl_|blendspace"),
    ("AI/actors", r"hkai|/navigation/|navmesh|pathfind|blackboard|\bai\b|ttai|_ai\b|npc|enemy|behavio|actor|avoidance|crowd"),
    ("audio", r"audio|sound|\bsnd|bgm|\bse_|voice|opus|vorbis|cri_|reverb|music|\batk\b"),
    ("UI/text", r"/ui/|harfbu|hb_|font|layout|screen|\blyt|message|\bpane\b|menu|widget|button|\bhud"),
    ("network/online", r"grpc|openssl|\bssl|protobuf|\.pb\.|http|socket|curl|/re2/|googleapis|ugc"),
    ("video/movie", r"movie|video|mkv|\bavc\b|h264"),
    ("input", r"\bhid\b|gyro|controller|\bpad\b|rumble|vibration|touch"),
    ("rendering", r"nvn|gfx|g3d|shader|texture|render|\bdraw|material|light|shadow|nvrm|nvstl|gpu|vertex|mesh|camera|viewport|occlu|cull|\bfog|bloom"),
    ("gameplay", r"game__|player|item|savedata|\bflag|quest|rupee|weapon|inventory|hookshot|ocarina|damage|attack"),
    ("maths", r"vector|matrix|quat|mat33|mat34|\bmath|sqrt|lerp|vec3"),
    ("OS/system", r"heap|memory|alloc|thread|mutex|file|resource|zstd|archive|sead|capacity|hkarray|container|serializ|reflect|/common/base|hash|\bjob\b|timer|monitor"),
]
KW = [(k, re.compile(r)) for k, r in KW]
# SDK export namespaces -> kind (the rest of the SDK: OS/system).
SDK_NS = [("audio", r"audio|atk|codec|opus|vorbis"), ("input", r"hid|irsensor|nfp"), ("video/movie", r"movie|mkvparser"),
          ("network/online", r"socket|ssl|nifm|web|friends|account|bcat|\bec\b|nsd|ldn|http|curl|prepo|nex|grpc"),
          ("rendering", r"nvn|NvRm|gpu|vi2?\b|image|gfx"), ("UI/text", r"swkbd|font|pl\b"),
          ("maths", r"^(a?(sin|cos|tan)h?f?|atan2f?|exp2?f?|logf?|log2f?|log10f?|powf?|sqrtf?|fmodf?|roundf?|floorf?|ceilf?|sincosf?|hypotf?)$")]
LIB_KIND = {"Havok Physics": "physics/collision", "Havok Cloth": "physics/collision", "Havok Geometry": "physics/collision",
            "Havok Navigation": "AI/actors", "Havok Animation": "animation", "Havok Common": "OS/system",
            "NintendoWare vfx3": "effects/particles", "NintendoWare ui": "UI/text", "protobuf": "network/online",
            "gRPC": "network/online", "OpenSSL": "network/online", "NVIDIA driver": "rendering", "CRI": "audio",
            "libunwind": "OS/system", "libc++abi": "OS/system"}
SITE_KIND = {"cloth": 2, "physics": 2, "rays": 2, "shapes": 2, "queries": 2, "anim": 1, "animation": 1,
             "actors": 3, "player": 3, "horse": 3, "navi": 3, "nav": 3, "steer": 3, "camera": 0,
             "sound": 6, "music": 6, "ocarina": 6, "song": 6, "render": 0, "present": 0, "output": 0, "shadow": 0,
             "light": 0, "texture": 0, "foliage": 0, "fog": 0, "dynres": 0, "jitter": 0, "occ": 0,
             "text": 7, "font": 7, "ui": 7, "hud": 7, "menu": 7, "layout": 7, "pause": 7, "pauseButtons": 7,
             "heap": 9, "barrier": 9, "frame": 9, "thread": 9, "pool": 9, "zstd": 9, "preload": 9, "ring": 9,
             "movie": 11, "items": 4, "rewards": 4, "rules": 4, "flags": 4, "state": 4, "spawn": 4, "saves": 4,
             "save": 4, "magic": 4, "jump": 4, "event": 4, "opening": 4, "time": 4, "turf": 4, "attach": 4,
             "wide": 0, "effect": 5, "vfx": 5, "fx": 5, "glue": 2, "bounds": 0, "visibility": 0, "crowd": 3}


def run(args, cwd=None, binary=False):
    r = subprocess.run(args, cwd=cwd, capture_output=True)
    if r.returncode:
        raise RuntimeError(f"{args[:4]}... failed: {r.stderr.decode(errors='replace')[:400]}")
    return r.stdout if binary else r.stdout.decode("utf-8", errors="replace")


def git_show(path, binary=False):
    return run(["git", "-C", str(GIT), "show", f"{REF}:{path}"], binary=binary)


def forge(*args):
    return run([PY, "-I", str(FORGE), "--repo", REPO, *args], cwd=GIT)


def lib_of(path):
    """A source path -> a short library name for grouping."""
    u = path.replace("\\", "/")
    m = re.search(r"HavokSDK/([A-Za-z]+)/([A-Za-z]+)", u) or re.search(r"\.\./\.\./([A-Za-z]+)/([A-Za-z]+)", u)
    if m:
        return "Havok " + m.group(1)
    m = re.search(r"NintendoWare/([A-Za-z0-9]+)", u)
    if m:
        return "NintendoWare " + m.group(1)
    for key, name in (("openssl", "OpenSSL"), ("grpc", "gRPC"), ("/src/core/", "gRPC"), ("protobuf", "protobuf"),
                      ("re2", "gRPC"), (".pb.cc", "protobuf"), ("nvstl", "NVIDIA driver"), ("nvrm", "NVIDIA driver"),
                      ("/sead", "sead"), ("App/Program/", "game program"), ("cri_", "CRI"), ("Unwind", "libunwind"),
                      ("Dwarf", "libunwind"), ("cxa_", "libc++abi")):
        if key in u:
            return name
    return None


def main():
    global REF
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--work", help="a builder work folder of a full build (gen/functions.txt, image/); default: this "
                    "checkout's, `dev.py paths work`")
    ap.add_argument("--out", help="where to write; default: <dev.py paths home>/function-map")
    ap.add_argument("--ref", default=REF, help="the commit whose sites, host code and profile count as main (default %(default)s)")
    ap.add_argument("--no-forge", action="store_true", help="skip the forge: reuse cache/prs.json as it is")
    ap.add_argument("--add-targets", type=int, metavar="N", help="add the N busiest open functions of low or medium "
                    "rewrite risk to claims.json as status target")
    ap.add_argument("--demo", action="store_true", help="write made-up data of the same shape (for pictures and tests)")
    a = ap.parse_args()
    t0 = time.time()
    REF = a.ref
    if a.add_targets is not None and a.add_targets < 0:
        sys.exit("update_map: --add-targets takes 0 or more")
    OUT = Path(a.out or Path(common.dev_home()) / "function-map")
    for f in [OUT, OUT / "cache", OUT / "cache/prs.json", *(OUT / x for x in ("claims.json", "map.json", "map.data.js",
              "map.html", "REPORT.md"))]:   # (the map is made from the game: never into a checkout, nor through a link)
        outside(f)
    OUT.mkdir(parents=True, exist_ok=True)
    if a.demo:
        return write(demo(), OUT, time.time() - t0)
    W = Path(a.work or common.work_dir(common.ROOT))
    for f in ("gen/functions.txt", "image/image.json", "image/image.bin"):
        if not (W / f).exists():
            sys.exit(f"update_map: {W} has no {f}: give --work a full build's work folder")
    if not a.no_forge and not FORGE.exists():
        sys.exit(f"update_map: no {FORGE} (Tooling beside the checkout: mise run setup), or run with --no-forge")
    CACHE = OUT / "cache"
    CACHE.mkdir(exist_ok=True)
    claims_file = OUT / "claims.json"
    if not claims_file.exists():
        claims_file.write_text(json.dumps({"_help": CLAIMS_HELP}, indent=2) + "\n", encoding="utf-8")
    gaps = []  # what could not be mapped, for the report

    # ---- functions ----
    addr, ninsn, unit = [], [], []
    units = {}
    for line in open(W / "gen/functions.txt"):
        p = line.split()
        addr.append(int(p[0], 16))
        ninsn.append(int(p[1]))
        unit.append(units.setdefault(p[2], len(units)))
    N = len(addr)
    fa = np.array(addr, dtype=np.int64)
    img = json.load(open(W / "image/image.json"))
    mods = [(m["name"], m["base"], m["base"] + m["size"]) for m in img["modules"]]
    modi = np.zeros(N, dtype=np.int64)
    for i, (_, lo, hi) in enumerate(mods):
        modi[(fa >= lo) & (fa < hi)] = i

    def fn_of(x):
        i = bisect.bisect_right(addr, x) - 1
        return i if i >= 0 and x < addr[i] + 4 * max(ninsn[i], 1) else None

    kind = np.full(N, KINDS.index("unknown"), dtype=np.int64)
    ksrc = np.zeros(N, dtype=np.int64)  # 0 none, 1 from its own names/strings, 2 guessed from neighbours
    lib = [None] * N
    name = {}

    # ---- names: SDK exports ----
    for nm, x in img["exports"].items():
        i = fn_of(x)
        if i is None or addr[i] != x:
            continue
        name.setdefault(i, nm)
        ns = re.match(r"_ZN?K?\d+(?:nn)?(\d+)?([A-Za-z_]+)", nm)
        key = ns.group(2) if ns else nm
        k = "OS/system"
        for kk, r in SDK_NS:
            if re.search(r, key) or re.search(r, nm[:40]):
                k = kk
                break
        kind[i] = KINDS.index(k)
        ksrc[i] = 1
    for i in range(N):  # modules without names: rtld and the SDK default to OS/system, subsdk0 (movie, opus) to video
        if ksrc[i] == 0 and mods[modi[i]][0] in ("rtld", "subsdk0"):
            kind[i] = KINDS.index("OS/system" if mods[modi[i]][0] == "rtld" else "video/movie")
            ksrc[i] = 1

    # ---- strings each function uses (ADRP + ADD pairs into rodata/data) ----
    b = open(W / "image/image.bin", "rb").read()
    B = img["base"]
    starts, texts = [], []
    for m in img["modules"]:
        for s in m["segments"]:
            if s["name"] in (".rodata", ".data"):
                for mm in re.finditer(rb"[\x20-\x7e]{4,}\x00", b[s["addr"] - B:s["addr"] - B + s["size"]]):
                    starts.append(s["addr"] + mm.start())
                    texts.append(mm.group()[:-1].decode())
    starts = np.array(starts, dtype=np.int64)
    uses = collections.defaultdict(set)
    feat = {k: np.zeros(N, dtype=np.int64) for k in FEATS}
    term = []   # the addresses of the branches that end a basic block (B, B.cond, CBZ/CBNZ, TBZ/TBNZ, BR, RET)
    for m in img["modules"]:
        t = next(s for s in m["segments"] if s["name"] == ".text")
        w = np.frombuffer(b, dtype="<u4", count=t["size"] // 4, offset=t["addr"] - B).astype(np.int64)
        pc = t["addr"] + 4 * np.arange(len(w), dtype=np.int64)
        ia = np.nonzero((w & 0x9F000000) == 0x90000000)[0]
        rd = w[ia] & 31
        imm = (((w[ia] >> 5) & 0x7FFFF) << 2) | ((w[ia] >> 29) & 3)
        page = (pc[ia] & ~0xFFF) + (np.where(imm & (1 << 20), imm - (1 << 21), imm) << 12)
        for k in (1, 2, 3):
            j = np.minimum(ia + k, len(w) - 1)
            wj = w[j]
            sel = np.nonzero(((wj & 0xFFC00000) == 0x91000000) & (((wj >> 5) & 31) == rd))[0]
            tg = page[sel] + ((wj[sel] >> 10) & 0xFFF)
            si = np.clip(np.searchsorted(starts, tg), 0, len(starts) - 1)
            good = starts[si] == tg
            fi = np.searchsorted(fa, pc[ia[sel]], side="right") - 1
            for f, s in zip(fi[good].tolist(), si[good].tolist()):
                uses[f].add(s)
        # what makes a native rewrite harder, counted per function from its instructions
        fi = np.searchsorted(fa, pc, side="right") - 1
        ok = fi >= 0
        masks = {
            "fp": (w & 0x0E000000) == 0x0E000000,                      # FP / SIMD data processing
            "sync": ((w & 0x3F000000) == 0x08000000) | ((w & 0x3B200C00) == 0x38200000)
                    | ((w & 0xFFFFF0DF) == 0xD503309F),                 # exclusives, acquire/release, LSE atomics, DMB/DSB
            "icall": (w & 0xFFFFFC1F) == 0xD63F0000,                   # BLR: virtual or pointer calls
            "calls": (w & 0xFC000000) == 0x94000000,                   # BL
            "svc": (w & 0xFFE0001F) == 0xD4000001,
            "fpctl": (w & 0xFFDFFFC0) == 0xD51B4400,                   # MRS/MSR FPCR, FPSR
        }
        term.append(pc[((w & 0xFC000000) == 0x14000000) | ((w & 0xFF000010) == 0x54000000)
                       | ((w & 0x7C000000) == 0x34000000) | ((w & 0xFFBFFC1F) == 0xD61F0000)])   # (BR and RET; BLR returns)
        for k, mk_ in masks.items():
            feat[k] += np.bincount(fi[ok & mk_], minlength=N)[:N]
        bl = np.nonzero(masks["calls"])[0]
        imm = w[bl] & 0x3FFFFFF
        tg = pc[bl] + 4 * np.where(imm & (1 << 25), imm - (1 << 26), imm)
        ti = np.clip(np.searchsorted(fa, tg), 0, N - 1)
        feat["callers"] += np.bincount(ti[fa[ti] == tg], minlength=N)[:N]
        del w, pc, fi, ok, masks
    del b
    nuse = collections.Counter(s for ss in uses.values() for s in ss)
    for f, ss in uses.items():
        strs = [texts[s] for s in ss]
        for s in ss:  # __PRETTY_FUNCTION__ text is the function's own name, unless an inlined helper's (used widely)
            if nuse[s] <= 2 and "::" in texts[s] and "(" in texts[s] and len(texts[s]) < 300 and f not in name:
                name[f] = texts[s]
        for s in strs:
            if ("/" in s or "\\" in s) and re.search(r"\.(cpp|c|cc)\b", s):  # headers are inlined anywhere
                lib[f] = lib[f] or lib_of(s)
        if ksrc[f]:
            continue
        score = collections.Counter()
        for s in strs:
            low = s.lower()
            wgt = 3 if ("/" in s or "\\" in s or "::" in s) else 1
            for k, r in KW:
                if r.search(low):
                    score[k] += wgt
        if score:
            best = max(score.values())
            k = next(k for k, _ in KW if score[k] == best)
            kind[f] = KINDS.index(k)
            ksrc[f] = 1

    # ---- Longshot main: sites, SDK entry hooks, HLE hooks ----
    status = {}  # function index -> {status, dev, pr, switch, note, src}

    def mark(i, rec):
        old = status.get(i)
        if old and old["status"] == "done" and rec["status"] != "done":
            return
        if old and old.get("note") and rec.get("note") and old["status"] == rec["status"]:
            rec = dict(rec, note=old["note"] + "; " + rec["note"])
        status[i] = rec

    build = next(m["build_id"] for m in img["modules"] if m["name"] == "main").lower()   # (the game build sites key)
    prof = lzma.decompress(git_show("assets/profiles/guest.profile.xz", binary=True)).decode()
    pb = re.search(r"build ([0-9a-f]+)", prof.split("\n", 1)[0])
    if not pb or pb.group(1).ljust(64, "0") != build.ljust(64, "0"):   # (ids of 20 or 32 bytes, zero-padded)
        gaps.append("the play profile was recorded on another game build than this work folder's: CPU work is off")
    sites = tomllib.loads(git_show("game/sites/sites.toml"))
    main_sites = {}
    for s in sites.get("site", []) + sites.get("location", []):
        bd = next((v for k, v in s.get("builds", {}).items() if build.startswith(k.lower())), {})
        if "fn" not in bd:
            continue
        i = fn_of(int(bd["fn"][2:], 16))
        if i is None:
            gaps.append(f"main site {s['name']}: {bd['fn']} is no lifted function")
            continue
        main_sites[s["name"]] = (i, bd)
        name.setdefault(i, s["name"])
        k = SITE_KIND.get(s["name"].split(".")[0])
        if k is not None and ksrc[i] != 1:
            kind[i] = k
            ksrc[i] = 1

    def part(bd):
        return f"+0x{bd['offset']:x}..+0x{bd['to']:x}" if "to" in bd else ("whole" if "offset" not in bd else f"at +0x{bd['offset']:x}")

    for sn, (i, bd) in main_sites.items():
        for pre, (sw, dev, pr) in MAIN_SITES.items():
            if sn.startswith(pre) and "within" not in bd:
                mark(i, {"status": "done", "dev": dev, "pr": pr, "switch": sw, "note": f"site {sn} ({part(bd)})", "src": "main sites.toml"})
    for h in img.get("hooks", []):
        i = fn_of(h["addr"])
        if i is None:
            continue
        sym = h["sym"]
        if "_ZN2nn2os" in sym and SYNC_RE.search(sym):
            mark(i, {"status": "done", "dev": SYNC_FAST[1], "pr": SYNC_FAST[2], "switch": SYNC_FAST[0], "note": "HLE nn::os sync (host Rust)", "src": "image.json hooks"})
        else:
            mark(i, {"status": "done", "dev": "HLE", "switch": "HLE", "note": "SDK import answered by host/ (HLE)", "src": "image.json hooks"})
    exports = img["exports"]
    for line in git_show_grep(r"^ENTRY_HOOK_SYM"):
        m = re.match(r"ENTRY_HOOK_SYM(?:_FROM|_AT)?\((\w+)", line)
        if m and m.group(1) in exports and (i := fn_of(exports[m.group(1)])) is not None:
            mark(i, {"status": "done", "dev": "main", "switch": "ENTRY_HOOK_SYM", "note": f"host/nn_libc.c entry hook {m.group(1)}", "src": "main host C"})
    nh = sum(1 for h in img.get("hooks", []) if fn_of(h["addr"]) is None)
    gaps.append(f"{nh} of {len(img.get('hooks', []))} HLE'd SDK imports are not lifted at all (no entry in functions.txt): not on the map")

    # ---- forge: open native PRs ----
    prs_file = CACHE / "prs.json"
    prs = json.loads(prs_file.read_text()) if prs_file.exists() else {}
    forge_read = not a.no_forge
    if forge_read:
        try:
            nums, stale = set(), []   # (older diffs go once the whole read has worked: the fallback still reads them)
            for q in PR_QUERIES:
                for line in forge("search", "--limit", "0", q).splitlines():
                    m = re.match(r"#(\d+)\s+PR\s+(open|wip)\s+(\S+)\s+(.*)", line)
                    if m and re.search(r"native", m.group(4), re.I):
                        nums.add(int(m.group(1)))
            for n in prs:
                if prs[n]["open"] and int(n) not in nums:   # (closed since the last read: merged, or given up)
                    prs[n]["merged"] = json.loads(forge("pr", "view", n, "--json")).get("state") == "merged"
                prs[n]["open"] = False
            for n in sorted(nums):
                v = json.loads(forge("pr", "view", str(n), "--json"))
                sha = v["head"]["sha"]
                dfile = CACHE / f"pr{n}-{sha[:12]}.diff"
                if not dfile.exists():
                    outside(dfile)
                    dfile.write_text(forge("pr", "diff", str(n)), encoding="utf-8")
                    stale += [old for old in CACHE.glob(f"pr{n}-*.diff") if old != dfile]
                prs[str(n)] = {"n": n, "title": v["title"], "author": v["author"], "state": "wip" if v.get("wip") else v["state"],
                               "head": sha, "open": True, "diff": dfile.name, "body": v.get("body") or ""}
            prs_file.write_text(json.dumps(prs, indent=1))
            for old in stale:
                old.unlink()
        except RuntimeError as e:   # (the forge unreachable or the sign-in out: the pull requests read last time)
            prs = json.loads(prs_file.read_text()) if prs_file.exists() else {}
            forge_read = False
            gaps.append("the forge could not be read, so the pull requests are the ones read last time: " + str(e)[-200:])
    by_fn = collections.defaultdict(list)  # function -> [(pr, target)]
    for key in sorted(prs, key=int):
        p = prs[key]
        dfile = CACHE / p.get("diff", f"pr{p['n']}-{p.get('head', '')[:12]}.diff")
        if dfile.is_file():
            p["targets"] = pr_targets(dfile.read_text(encoding="utf-8"), p.get("body", ""), build)
        p.setdefault("targets", [])
        for t in p["targets"]:
            x = exports.get(t["sym"]) if t.get("sym") else int(t["fn"][2:], 16)
            i = fn_of(x) if x else None
            if i is None:
                gaps.append(f"#{p['n']}: {t.get('sym') or t['fn']} maps to no lifted function")
                continue
            if not p["open"]:
                # closed since: merged work shows on main as its site
                if p.get("merged") and t.get("site") and t["site"] in main_sites:
                    mark(main_sites[t["site"]][0], {"status": "done", "dev": p["author"], "pr": p["n"], "note": f"site {t['site']} (merged)", "src": "main sites.toml + PR"})
                continue
            by_fn[i].append((p, t))
    for i, lst in by_fn.items():
        p, t = lst[0]  # the lowest number: a stacked PR's diff repeats the ones under it
        also = sorted({q["n"] for q, _ in lst if q["n"] != p["n"]})
        hows = {x["how"] for q, x in lst if q is p}
        wired = sorted(h for h in hows if h.startswith(("site ", "SDK entry hook")))
        note = ("wired: " + ", ".join(wired)) if wired else ("kernel kept unwired" if "described, unwired" in hows else "named in the PR's description")
        sw = next((x.get("switch") for q, x in lst if q is p and x.get("switch")), None)
        mark(i, {"status": "pr", "dev": p["author"], "pr": p["n"], "switch": sw, "note": note
                 + (f"; also in #{', #'.join(map(str, also))}" if also else ""), "src": "forge PR"})
    # ---- claims.json overrides ----
    try:
        claims = json.loads(claims_file.read_text(encoding="utf-8") or "{}")
        for key, c in claims.items():
            if not key.startswith("_"):
                ends = [int(x.strip().removeprefix("f_").removeprefix("0x"), 16) for x in key.split("-")]
                assert len(ends) <= 2 and isinstance(c, dict) and isinstance(c.get("pr", 0), int), key
                assert c.get("status") in ("done", "pr", "claimed", "target", "unclaimed"), f"{key}: status"
                assert all(isinstance(c.get(k, ""), str) for k in ("dev", "switch", "note")), f"{key}: dev, switch, note"
    except (ValueError, AssertionError, AttributeError) as e:
        sys.exit(f"update_map: {claims_file}: {e}: keys are f_<hex> or f_<hex>-f_<hex>, values objects with a status "
                 "(done, pr, claimed, target or unclaimed), pr a number, dev, switch and note text")
    nclaims = 0
    manual = set()   # (functions a hand-written claim settles: --add-targets leaves them alone)
    for key, c in claims.items():
        if key.startswith("_"):
            continue
        nclaims += 1
        ends = [int(x.strip().removeprefix("f_").removeprefix("0x"), 16) for x in key.split("-")]
        if len(ends) == 1:
            idx = [fn_of(ends[0])]
        else:
            lo, hi = bisect.bisect_left(addr, ends[0]), bisect.bisect_left(addr, ends[1])
            idx = list(range(lo, hi))
        for i in idx:
            if i is None:
                gaps.append(f"claims.json {key}: no lifted function")
                continue
            if c["status"] != "target":
                manual.add(i)
            if c.get("status") == "unclaimed":
                status.pop(i, None)
            elif c.get("status") == "target" and status.get(i, {}).get("status", "target") != "target":
                gaps.append(f"claims.json {key}: a target, but the map has it as {status[i]['status']}: left so")
            else:
                status[i] = {**status.get(i, {}), **c, "src": "claims.json"}

    counts = collections.Counter(s.get("pr") for s in status.values() if s["status"] == "pr")
    for p in prs.values():
        p["funcs"] = counts.get(p["n"], 0)
        if p["open"] and not p["funcs"]:
            gaps.append(f"#{p['n']} ({p['author']}): " + ("every function it names is credited elsewhere (a lower PR it is stacked on, or claims.json)" if p["targets"]
                        else "open, title says native, no game function found in its diff or description"))

    # ---- neighbours fill kind and library (functions of one source file sit together) ----
    def fill(vals, known, unknown_val, max_gap):
        idx = [i for i in range(N) if known(i)]
        for a_, b_ in zip(idx, idx[1:]):
            if 1 < b_ - a_ <= max_gap and vals[a_] == vals[b_] and modi[a_] == modi[b_]:
                for j in range(a_ + 1, b_):
                    if vals[j] == unknown_val:
                        yield j, vals[a_]
    unk = KINDS.index("unknown")
    for j, v in list(fill(lib, lambda i: lib[i] is not None, None, 3000)):
        lib[j] = v
    for i in range(N):  # a library says what its unnamed functions do
        if ksrc[i] != 1 and lib[i] in LIB_KIND:
            kind[i] = KINDS.index(LIB_KIND[lib[i]])
            ksrc[i] = 2
    for j, v in list(fill(kind, lambda i: ksrc[i] == 1, unk, 400)):
        kind[j] = v
        ksrc[j] = 2
    sdk = [m[0] for m in mods].index("sdk") if "sdk" in [m[0] for m in mods] else -1
    for i in range(N):  # the SDK is system libraries: its unnamed rest is OS/system, guessed
        if kind[i] == unk and modi[i] == sdk:
            kind[i] = KINDS.index("OS/system")
            ksrc[i] = 2
    for i in range(N):
        if lib[i] is None:
            lib[i] = mods[modi[i]][0] if mods[modi[i]][0] != "main" else "game (unattributed)"

    # ---- CPU layer: the guest profile's block counts x block lengths (dynamic instructions, estimated) ----
    cpu = np.zeros(N, dtype=np.int64)
    blocks = collections.defaultdict(list)
    cur = None
    for line in prof.splitlines():
        if line.startswith("b "):
            _, x, c = line.split()
            blocks[cur].append((int(x, 16), int(c)))
        elif line.startswith("f "):
            cur = int(line.split()[1], 16)
    term = np.sort(np.concatenate(term))
    for e, bl in blocks.items():
        bl.sort()
        for k, (x, c) in enumerate(bl):  # a block ends at its first branch, the next listed block or its function's end
            i = fn_of(x)
            if i is None:
                continue
            end = addr[i] + 4 * ninsn[i]
            t = int(np.searchsorted(term, x))
            if t < len(term):
                end = min(end, int(term[t]) + 4)
            if k + 1 < len(bl) and bl[k + 1][0] > x:
                end = min(end, bl[k + 1][0])
            cpu[i] += c * (end - x) // 4
    prof_head = prof.split("\n", 1)[0]
    del prof, blocks

    # ---- rewrite risk: a heuristic 0-100 from the instruction features (README: "Rewrite risk") ----
    risk = risk_of(ninsn, feat)

    # ---- --add-targets: the busiest open functions a rewrite can start on, into claims.json ----
    if a.add_targets is not None:   # (replaces the targets listed before: the list is the N busiest as of this run)
        for k in [k for k, c in claims.items() if not k.startswith("_") and c.get("status") == "target"]:
            del claims[k]
        for i in [i for i, s_ in status.items() if s_["status"] == "target"]:
            del status[i]
        rank = [i for i in np.argsort(-cpu, kind="stable").tolist() if i not in status and i not in manual and risk[i] < 50 and cpu[i] > 0]
        tot = cpu.sum()
        for i in rank[:a.add_targets]:
            note = (f"next target: {100 * cpu[i] / tot:.2f} % of CPU work, risk {risk[i]}, {KINDS[kind[i]]}"
                    + (f", {name[i][:80]}" if i in name else ""))
            claims[f"f_{addr[i]:08x}"] = status[i] = {"status": "target", "note": note}
            status[i] = dict(status[i], src="claims.json")
        claims_file.write_text(json.dumps(claims, indent=2) + "\n", encoding="utf-8")
        nclaims = sum(1 for k in claims if not k.startswith("_"))

    # ---- write ----
    libs = sorted(set(lib))
    li = {x: k for k, x in enumerate(libs)}
    out = {
        "meta": {"made": time.strftime("%Y-%m-%d %H:%M"), "base": W.parent.name if W.name == "work" else W.name, "main": run(["git", "-C", str(GIT), "rev-parse", "--short=9", REF]).strip(),
                 "functions": N, "profile": prof_head + " (assets/profiles/guest.profile.xz: block counts x block lengths)", "work": str(W),
                 "forge": "searched " + ", ".join(PR_QUERIES) if forge_read else "not read (the last read's pull requests)", "claims": nclaims, "gaps": gaps},
        "modules": [m[0] for m in mods], "kinds": KINDS, "libs": libs, "units": list(units),
        "addr": [f"{x:08x}" for x in addr], "size": [4 * n for n in ninsn], "module": modi.tolist(), "kind": kind.tolist(),
        "ksrc": ksrc.tolist(), "lib": [li[x] for x in lib], "unit": unit, "cpu": cpu.tolist(),
        "risk": risk.tolist(), **{f"f_{k}": feat[k].tolist() for k in FEATS},
        "name": {str(i): n for i, n in name.items()},
        "status": {str(i): s for i, s in status.items()},
        "prs": [{k: p[k] for k in ("n", "title", "author", "state", "funcs")} for p in sorted(prs.values(), key=lambda p: p["n"]) if p["open"]],
    }
    write(out, OUT, time.time() - t0)


def outside(f):
    """f, links followed, is not in this checkout (what the map writes is made from the game), else stop"""
    if (GIT.resolve() / ".git").exists() and GIT.resolve() in [f.resolve(), *f.resolve().parents]:
        sys.exit(f"update_map: {f} is inside the checkout {GIT}: what it writes is made from the game and stays "
                 "out of it; give --out a folder elsewhere")


def risk_of(ninsn, feat):
    """0-100: how hard a function is to rewrite natively and match bit for bit, from its instruction features"""
    n = np.maximum(np.array(ninsn), 1)
    risk = (np.clip(10 * np.log10(n / 20), 0, 30)                      # size: more to match bit for bit
            + np.minimum(20, 40 * feat["fp"] / n)                         # float share: rounding, FMA, NaN rules
            + 10 * (feat["fpctl"] > 0)                                   # reads or sets FPCR/FPSR
            + 20 * (feat["sync"] > 0)                                    # atomics, barriers: thread ordering
            + np.minimum(15, 5 * np.sqrt(feat["icall"]))                 # virtual calls back into lifted code
            + np.minimum(10, 2 * np.sqrt(feat["calls"]))                 # calls out: glue or more to port
            + 15 * (feat["svc"] > 0))                                    # system calls
    return np.clip(np.rint(risk), 0, 100).astype(np.int64)


def demo(n=24000, seed=7):
    """Made-up data of map.json's shape: no game, build or forge involved (pictures, tests)"""
    rng = np.random.default_rng(seed)
    nk = len(KINDS)
    units = [f"demo_unit_{u:02d}.c" for u in range(60)]
    unit = np.sort(rng.integers(0, len(units), n))
    ukind = rng.choice(nk, len(units), p=np.r_[np.full(nk - 1, 0.6 / (nk - 1)), 0.4])   # each unit mostly one kind
    kind = np.where(rng.random(n) < 0.8, ukind[unit], rng.integers(0, nk, n))
    ninsn = np.maximum(4, rng.lognormal(4.0, 1.3, n).astype(np.int64))
    addr = 0x10004000 + 4 * np.r_[0, np.cumsum(ninsn)[:-1]]
    hot = rng.random(n) < 0.08
    cpu = np.where(hot, rng.lognormal(7, 1.7, n).astype(np.int64), 0) + np.where(rng.random(n) < 0.3, rng.integers(1, 50, n), 0)
    feat = {"fp": (ninsn * rng.beta(0.6, 3, n)).astype(np.int64), "sync": (rng.random(n) < 0.12) * rng.integers(1, 6, n),
            "icall": rng.poisson(1.5, n), "calls": rng.poisson(ninsn / 25), "svc": (rng.random(n) < 0.002).astype(np.int64),
            "fpctl": (rng.random(n) < 0.003).astype(np.int64), "callers": rng.poisson(3, n)}
    libs = ["game (unattributed)", "Demo engine", "Demo middleware", "sdk"]
    module = (rng.random(n) < 0.15).astype(np.int64)
    lib = np.where(module == 1, 3, rng.choice(3, n, p=[0.6, 0.25, 0.15]))
    ksrc = rng.choice(3, n, p=[0.4, 0.3, 0.3])
    name = {i: f"Demo::{KINDS[kind[i]].split('/')[0].title()}::Function{i}" for i in rng.choice(n, n // 10, replace=False).tolist()}
    order = np.argsort(-cpu, kind="stable").tolist()
    risk = risk_of(ninsn, feat)
    status, prs = {}, []
    for k, (st, dev, pr, cnt) in enumerate([("done", "dev-a", 90001, 6), ("pr", "dev-b", 90002, 8), ("pr", "dev-c", 90003, 3),
                                             ("claimed", "dev-d", None, 4)]):
        for i in order[2 + k * 9:2 + k * 9 + cnt]:
            status[i] = {"status": st, "dev": dev, "pr": pr, "switch": f"HOS_NATIVE_DEMO_{k}" if pr else None,
                         "note": "demo", "src": "demo"}
        if st == "pr":
            prs.append({"n": pr, "title": f"perf(native): demo rewrite {k}", "author": dev, "state": "open", "funcs": cnt})
    for i in [i for i in order if i not in status and risk[i] < 50][:10]:
        status[i] = {"status": "target", "note": "next target (demo)", "src": "demo"}
    return {"meta": {"made": time.strftime("%Y-%m-%d %H:%M"), "demo": True, "base": "demo", "main": "demo", "functions": n,
                     "profile": "made up (demo)", "forge": "not read (demo)", "claims": 0, "work": "none (demo)",
                     "gaps": ["Synthetic demo data: every function, name and number here is made up."]},
            "modules": ["main", "sdk"], "kinds": KINDS, "libs": libs, "units": units,
            "addr": [f"{x:08x}" for x in addr.tolist()], "size": (4 * ninsn).tolist(), "module": module.tolist(),
            "kind": kind.tolist(), "ksrc": ksrc.tolist(), "lib": lib.tolist(), "unit": unit.tolist(), "cpu": cpu.tolist(),
            "risk": risk.tolist(), **{f"f_{k}": v.tolist() for k, v in feat.items()},
            "name": {str(i): v for i, v in name.items()}, "status": {str(i): v for i, v in status.items()}, "prs": prs}


def write(o, out, secs):
    """map.json, map.data.js (the same, for map.html opened from disk), map.html and REPORT.md into out"""
    txt = json.dumps(o, separators=(",", ":"))
    (out / "map.json").write_text(txt, encoding="utf-8")
    (out / "map.data.js").write_text("window.MAP=" + txt + ";\n", encoding="utf-8")
    (out / "map.html").write_bytes((HERE / "map.html").read_bytes())
    rep = report(o)
    (out / "REPORT.md").write_text(rep, encoding="utf-8")
    print(rep.split("\n## Next targets")[0])
    print(f"({secs:.0f} s) wrote {out / 'map.html'} and {out / 'REPORT.md'}")


def report(o, top=30):
    """REPORT.md: the map as text, for agents and for reading without a browser"""
    m, size, cpu, st = o["meta"], o["size"], o["cpu"], o["status"]
    tot_b, tot_c = sum(size) or 1, sum(cpu) or 1
    pc = lambda c: f"{100 * c / tot_c:.2f} %"
    kb = lambda b: f"{b / 1e3:.1f} KB"
    lv = lambda r: "low" if r < 25 else "medium" if r < 50 else "high"
    fn = lambda i: "f_" + o["addr"][i]

    def why(i):
        n = max(size[i] // 4, 1)
        w = [f"{n} instructions"]
        if o["f_fp"][i] * 5 > n:
            w.append(f"{100 * o['f_fp'][i] // n} % float")
        if o["f_sync"][i]:
            w.append("atomics or barriers")
        if o["f_fpctl"][i]:
            w.append("FPCR/FPSR")
        if o["f_svc"][i]:
            w.append("system calls")
        if o["f_icall"][i]:
            w.append(f"{o['f_icall'][i]} indirect calls")
        if o["f_calls"][i]:
            w.append(f"{o['f_calls'][i]} calls out")
        return ", ".join(w)

    def table(head, rows):
        return "| " + " | ".join(head) + " |\n|" + "---|" * len(head) + "\n" + "".join("| " + " | ".join(map(str, r)) + " |\n" for r in rows)

    agg = collections.defaultdict(lambda: [0, 0, 0])
    for i in range(len(size)):
        s = st.get(str(i)) or {"status": "open"}
        k = "open" if s["status"] in ("target", "unclaimed") else s["status"]
        a = agg[(k, s.get("dev") or "", s.get("pr") or "")]
        a[0] += 1
        a[1] += size[i]
        a[2] += cpu[i]
    rows = sorted(agg.items(), key=lambda kv: (["done", "pr", "claimed", "open"].index(kv[0][0]), -kv[1][2]))
    rk, rc = collections.Counter(), collections.Counter()
    for r, c in zip(o["risk"], cpu):
        rk[lv(r)] += 1
        rc[lv(r)] += c
    nxt = sorted((i for i in range(len(size)) if (st.get(str(i)) or {"status": "target"})["status"] == "target"
                  and o["risk"][i] < 50 and cpu[i] > 0), key=lambda i: -cpu[i])[:top]
    kc = collections.Counter()
    for k, c in zip(o["kind"], cpu):
        kc[o["kinds"][k]] += c
    return ("# Native rewrite map: report\n\n"
            + ("**Synthetic demo data: every function, name and number here is made up.**\n\n" if m.get("demo") else
               "**Local only.** Function addresses, sizes and names here come from a build of the game: never commit, "
               "upload or post this file or the map.\n\n")
            + f"Made {m['made']} from the build in `{m['work']}` and Longshot {m['main']}: {m['functions']} lifted functions, "
            f"{tot_b / 1e6:.1f} MB of code. CPU work: {m['profile']}. Pull requests: forge {m['forge']}. "
            f"claims.json entries applied: {m['claims']}.\n\n"
            "## How to read it\n\n"
            "- **CPU work** is each function's share of the guest instructions the committed play profile executed "
            "(block counts times block lengths): an estimate of where lifted code spends time, not a timing.\n"
            "- **Status**: `done` is rewritten natively on main (a hook site, an SDK entry hook or an HLE'd import), `pr` "
            "is rewritten in an open pull request, `claimed` is someone's in claims.json, `open` is nobody's. A `target` "
            "in claims.json is a listed next target and still counts as open.\n"
            "- **Rewrite risk** (0-100, a heuristic from the instructions: size, float share, atomics, FPCR, system calls, "
            "indirect and outgoing calls): low under 25, medium under 50, high from 50.\n\n"
            "## Who has what\n\n"
            + table(["status", "who", "PR", "functions", "code", "CPU work"],
                    [(k[0], k[1], f"#{k[2]}" if k[2] else "", v[0], kb(v[1]), pc(v[2])) for k, v in rows])
            + "\n## Open pull requests\n\n"
            + table(["PR", "author", "title", "functions"], [(f"#{p['n']}", p["author"], p["title"], p["funcs"]) for p in o["prs"]])
            + "\n## Rewrite risk\n\n"
            + table(["level", "functions", "CPU work"], [(k, rk[k], pc(rc[k])) for k in ("low", "medium", "high")])
            + "\n## CPU work by what it does\n\n"
            + table(["kind", "CPU work"], [(k, pc(c)) for k, c in kc.most_common()])
            + f"\n## Next targets\n\nThe {len(nxt)} busiest functions nobody has, of low or medium rewrite risk; "
            "`listed` ones are in claims.json as targets.\n\n"
            + table(["function", "CPU work", "code", "risk", "why", "does", "where", "name", "listed"],
                    [(fn(i), pc(cpu[i]), kb(size[i]), o["risk"][i], why(i), o["kinds"][o["kind"][i]],
                      f"{o['modules'][o['module'][i]]}, {o['libs'][o['lib'][i]]}", (o["name"].get(str(i)) or "")[:70].replace("|", "/"),
                      "yes" if str(i) in st else "") for i in nxt])
            + "\n## What the map can't see\n\n" + "".join(f"- {g}\n" for g in m["gaps"])
            + "\n## Update it, claim work\n\n"
            "- Regenerate: `python -I scripts/function_map/update_map.py` (`--no-forge` reuses the cached pull requests, "
            "`--work DIR` takes another build). Open `map.html` beside this file.\n"
            "- Claim a function, mark one done or list targets: edit `claims.json` beside this file (its `_help` says how; "
            "`--add-targets N` lists the N busiest open ones of low or medium risk), then run the update again.\n")


def git_show_grep(pattern):
    r = subprocess.run(["git", "-C", str(GIT), "grep", "-h", "-E", pattern, REF, "--", "host/*.c", "game/*.c"], capture_output=True)
    return r.stdout.decode(errors="replace").splitlines()


def pr_targets(diff, body, build):
    """The game functions a native PR rewrites: sites it adds, SDK entry hooks it adds, switches naming f_ addresses,
    and its description's table rows and bullets naming f_ addresses (kernels kept unwired have no site)."""
    out, cur_file, site, table, sub = [], "", None, None, None
    gone = {(m.group(1), f) for m in re.finditer(r"^-SW\((\w+).*$", diff, re.M)   # (a switch's row reworded: not new)
            for f in re.findall(r"f_8[0-9a-f]{7}", m.group(0))}
    for line in diff.splitlines():
        if line.startswith("+++ "):
            cur_file = line[6:]
            site = table = None
            continue
        if line.startswith("@@"):   # (a hunk: what came before is no longer the table it is in)
            site = table = sub = None
            continue
        if line.startswith(("-", "\\")) or not line:
            continue
        s, added = line[1:], line[0] == "+"
        if cur_file.endswith("sites.toml"):   # (the table and its name may be context lines)
            if m := re.match(r"\[\[(\w+)\]\]", s):
                table, site, sub = m.group(1), None, None
            elif m := re.match(r"\[(\w+)\.builds\.([0-9a-f]+)\]", s):   # (the [site.builds.<id>] form)
                table, sub = m.group(1), m.group(2)
            elif m := re.match(r'name = "([^"]+)"', s):
                site = m.group(1)
            elif not added or table == "location":
                continue
            elif m := re.match(r'builds\.([0-9a-f]+) = \{ fn = "(f_[0-9a-f]{8})"(.*)\}', s):
                if build.startswith(m.group(1)) and "within" not in m.group(3):
                    out.append({"fn": m.group(2), "site": site, "how": f"site {site or '(unnamed in the diff)'}"})
            elif sub and build.startswith(sub) and (m := re.match(r'fn = "(f_[0-9a-f]{8})"', s)):
                out.append({"fn": m.group(1), "site": site, "how": f"site {site or '(unnamed in the diff)'}"})
        elif not added:
            continue
        elif m := re.match(r"ENTRY_HOOK_SYM(?:_FROM|_AT)?\((\w+)\s*[,)]", s):
            if cur_file.endswith(".c") and "/tests/" not in "/" + cur_file:   # (the builder reads them from .c files)
                out.append({"sym": m.group(1), "how": f"SDK entry hook {m.group(1)}"})
        elif s.startswith("SW(") and (sw := re.match(r"SW\((\w+)", s)):
            for f in set(re.findall(r"f_8[0-9a-f]{7}", s)) - {f for w, f in gone if w == sw.group(1)}:
                out.append({"fn": f, "switch": sw.group(1), "how": f"switch {sw.group(1)}"})
    for line in body.splitlines():
        l = line.strip()
        if l.startswith(("|", "-", "*")) and (fs := re.findall(r"f_8[0-9a-f]{7}", l)):
            how = "described, unwired" if re.search(r"unwired|slower", l) else "described"
            for f in dict.fromkeys(fs):
                out.append({"fn": f, "how": how})
    sw = re.findall(r"^\+SW\((HOS_NATIVE_\w+)", diff, re.M)
    for t in out:
        t.setdefault("switch", sw[0] if len(set(sw)) == 1 else None)
    return out


if __name__ == "__main__":
    main()
