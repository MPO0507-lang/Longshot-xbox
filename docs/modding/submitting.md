# Submitting a mod to the Longshot mods index

Every player has [MagicBeanDev/LongshotMods](https://git.magicbean.dev/MagicBeanDev/LongshotMods), the Longshot mods
index, in their sources from the start ([the default repo](publishing.md#the-default-repo)): its mods are in the
launcher's Repositories and the game's Mods tab without anyone adding anything. Getting your mod there is a pull
request to the index, which the mods website can open for you.

The index is **only an index**. It hosts none of your mod's files: your mod lives in your own git repository, and the
index records where each release is (a commit, or a package you host) and its content hash. This page is the guide:
where to host the mod, how to make a release, how to submit it, and a CI workflow to copy. The full rules are in
LongshotMods' [README](https://git.magicbean.dev/MagicBeanDev/LongshotMods/src/branch/main/README.md) and its
[submitter's guide](https://git.magicbean.dev/MagicBeanDev/LongshotMods/src/branch/main/docs/submitting.md).

To run a repo of your own instead, signed with your own key, see [publishing](publishing.md#set-up-your-own-repository).

**Steps:** [1. Host it](#1-host-the-mod) · [2. Make a release](#2-make-a-release) · [3. Submit it](#3-submit-it) ·
[4. Checked and published](#4-checked-merged-and-published) · [Later](#later-releases-co-owners-withdrawals) ·
[Example CI](#example-ci-a-release-from-a-tag)

## 1. Host the mod

Put the mod in a **public git repository** of its own. GitHub or GitLab is recommended; any host that serves git
over `https://` works the same (Codeberg, git.magicbean.dev, another Forgejo or Gitea). The index fetches your release
over https, without credentials: a private repository can't be read.

- **The layout.** `mod.toml` at the repository's root, or in a folder of it (you give that folder as the release's
  `path`). `Longshot.exe mod init` makes the files a mod needs, and its `.gitignore` leaves out what the tools write
  ([your first mod](getting-started.md#2-make-the-mod)).
- **The id.** `mod.toml`'s `id` is `<owner>/<name>`, and `<owner>` is **your account on git.magicbean.dev** (or an
  organisation there you are a public member of), even when the code is on GitHub or GitLab. Change `local/` to it
  before the first release. Sign in to git.magicbean.dev once (with Discord) to have an account. A mod's id
  never changes once it is published ([ids](manifest.md#ids)).
- **The licence.** `license` in `mod.toml`, an open licence as an SPDX expression (`MIT`, `GPL-3.0-or-later`), and
  its text in a `LICENSE` file. A mod built into the game (hook sites, ExeFS patches) needs a GPL-compatible licence;
  a mod with no code may also use CC0, CC-BY or CC-BY-SA. Give `description` and `sourceCode` (your repository's page)
  too: the index shows them ([every field](manifest.md#every-field)).
- **The source, nothing built.** Commit `src/`, never a `dist/`: the game compiles TypeScript itself
  ([how TypeScript runs](scripting.md#how-typescript-runs)). A player gets what [`mod pack`](tools.md#pack) would ship:
  `mod.toml`, `src/`, `vendor/`, the mod's assets, data, README and licences. Tests, `types/`, `node_modules/`, the
  npm and TypeScript project files and dot files stay in your repository and are not shipped.
- **Never in it**: game files, keys, or anything made from the game (dumps, extracted assets, a generated
  `*.skeleton.gltf`), not even in the repository's history. No compiled programs or bytecode either. At most 2 MiB of
  script.
- **No `.gitattributes` that changes the files git checks out.** A line with `text` (`* text=auto`), `eol`, `ident`,
  a `filter` (Git LFS's too) or `working-tree-encoding`, in the mod's folder or any folder above it, is refused: a
  player's builder checks out the bytes as committed, and the content hash is over those. Remove such lines. No links
  or submodules among the mod's files either, and no file name Windows can't check out anywhere in the repository
  (`aux.ts`, a name ending in a dot, `:` in a name).

## 2. Make a release

Raise `version` in `mod.toml` (three numbers, `1.2.0`), commit, tag the commit with that version, and
push both:

```sh
git commit -am "Release 1.2.0"
git tag v1.2.0
git push origin HEAD v1.2.0
```

A release in the index is one of two kinds:

| Kind | What the index records | What you build |
|---|---|---|
| **Git** (simplest) | your repository's URL, the full commit id (and the tag, when you give one), and the mod's folder | nothing |
| **Package** | the HTTPS URLs of an `.lsmod` you host (mirrors allowed), and its content hash | the package, with `Longshot.exe mod pack` |

**Git is the simplest**: the index pins the commit, so you build and upload nothing, and a player's builder fetches
that commit from your repository. But it fetches it with the PC's own `git` program, which many Windows PCs don't
have. **A package** needs nothing on the player's PC but the download, so choose one when you want every player to
be able to install the mod, or when the repository is much larger than the mod. Each release is one kind or the other,
never both.

For a package release:

```sh
Longshot.exe mod pack
```

in the mod's folder checks the mod, writes `<owner>.<name>_<version>.lsmod` there and prints its `content hash:`
(`--output json` before `mod` gives it as `result.sha256`). Upload the `.lsmod` where it stays forever at one URL: a
GitHub or GitLab release's file is a good place ([the CI below](#example-ci-a-release-from-a-tag) does it). The content
hash is the same for the folder, the package and the commit ([the content hash](publishing.md#the-content-hash)).
**Never change a file once it is submitted**: the index and every player's builder refuse one whose files differ
from the hash. A package is at most 512 MiB.

Every mod your mod requires (a dependency with no prefix, or `~`) must already be in the index: publish a library
first, then the mod that needs it.

Before you submit, check the release as players will get it: `Longshot.exe mod check --types` and `Longshot.exe mod
test` in the mod's folder ([check](tools.md#check), [testing](testing.md)).

## 3. Submit it

A submission is one file in LongshotMods, `mods/<owner>/<name>.toml`, added or changed by a pull request. You can
write it yourself, or let the website write it.

### On the website

1. Open the mods website, [longshot-mods.magicbean.dev](https://longshot-mods.magicbean.dev), and sign in with your
   git.magicbean.dev account.
2. Go to **Publish a mod**, paste your repository's address as you would clone it
   (`https://github.com/you/your-mod.git`; a pasted page of the repository is turned into its clone address), and give
   the folder when `mod.toml` is not at the root.
3. Find its tags and pick the release's tag. For a package release, give its URL instead (one per line for mirrors).
4. Check the release. The preview is the index's own check: the id, version, permissions, licence, content hash, any
   problem that would refuse it, and whether a Big Bean must look at it first.
5. For a mod new to the index, give its one-line summary and its tags (up to 8: `a-z`, `0-9` and `-`). Optionally
   give an icon and up to 8 screenshots, at `https://` addresses you host (a file in your repository works): given
   for a mod already in the index, they replace its pictures.
6. Open the pull request. The site opens it from your account, so the check judges it like any other.

**Your mods**, on the site, lists your mods and your pull requests to the index.

### By hand

Fork [MagicBeanDev/LongshotMods](https://git.magicbean.dev/MagicBeanDev/LongshotMods), add
`mods/<owner>/<name>.toml`, and open a pull request titled `mod(<owner>/<name>): <what changes>`, such as
`mod(mooki/heart-tracker): release 1.2.0`. One mod per pull request, and change nothing else.

```toml
# mods/mooki/heart-tracker.toml
owner_id = 1234          # your account's numeric id on git.magicbean.dev
summary  = "Your hearts on the HUD."
tags     = ["hud"]
icon     = "https://raw.githubusercontent.com/mooki/heart-tracker/main/icon.png"        # optional
screenshots = ["https://raw.githubusercontent.com/mooki/heart-tracker/main/shot1.png"] # optional, up to 8

[[release]]
version = "1.2.0"
tag     = "v1.2.0"       # optional; when given, it must name the commit
git     = { url = "https://github.com/mooki/heart-tracker.git", commit = "<the full commit id>" }
# add path = "mod" in git when mod.toml is in a folder

# or a package you host:
# [[release]]
# version = "1.3.0"
# files   = ["https://github.com/mooki/heart-tracker/releases/download/v1.3.0/mooki.heart-tracker_1.3.0.lsmod"]
# sha256  = "<the content hash mod pack printed>"
```

- `owner_id` is your account's numeric id: `id` at <https://git.magicbean.dev/api/v1/user> while you are signed in to
  the forge. The check says so when it is wrong.
- Everything else a player sees (the mod's name, description, source link, permissions, licence, dependencies, size)
  is read from the release's own `mod.toml`. An unknown key in the file is refused.
- To run the same check on your PC before you open the pull request, from a clone of LongshotMods (Python 3.11 or
  newer, and `git`): `python3 -I tools/check_entry.py mods/<owner>/<name>.toml`.

### Pictures

The icon and screenshots are PNG or JPEG, at most 4 MiB each, each side 16 to 4096 pixels. The index copies each one
once, when it publishes, and serves its copy: players' launchers never ask your host for anything. So a picture you
change at the same address does not change in the index: to change one, give a new address (`?v=2` will do).

## 4. Checked, merged and published

The pull request's check fetches your release as a player's builder would and reads its files as data (nothing of the
mod runs): the paths, the owner, the title, the files, the manifest, the dependencies, the content and the licence
([what is checked](https://git.magicbean.dev/MagicBeanDev/LongshotMods/src/branch/main/README.md#what-is-checked)). Its
summary gives the release's content hash and the exact entry players will get.

Some releases also need a Big Bean's approving review
([the table](https://git.magicbean.dev/MagicBeanDev/LongshotMods/src/branch/main/README.md#what-a-big-bean-approves)):

- **A mod new to the index**: once, for its first release.
- **Every release** that replaces game files (`romfs/`, files in the game's formats), or is built into the game (hook
  sites, ExeFS patches, cheats) or asks for an unsafe permission.
- **A release that adds a permission of medium risk or more** (`state.write`, `net:...`, `items.grant`, `gfx.shader`,
  ...) that the previous published version did not have.

Any other release (scripts, typed patches, texts, your own textures, sounds, models and shaders) merges once the check
passes. A merged release is signed and published **within about 10 minutes**, and players get it when their sources
are next refreshed.

## Later: releases, co-owners, withdrawals

- **A new version**: tag it, then submit again on the website, or add another `[[release]]` at the end of the same
  file. A published release never changes and is never removed, and a version is never released twice.
- **Co-owners**: add the numeric ids of the accounts that may submit releases with you to `co_owners`. Only the owner
  changes that list. Any public member of an organisation can submit its mods. To hand a mod to someone else, add them
  as a co-owner: a mod's id never moves to another owner.
- **A bad release**: publish a fixed version. To take a release away from players, ask a maintainer to withdraw it
  (only maintainers can): it stays listed, marked withdrawn, so the launcher can warn the players who have it.

## Example CI: a release from a tag

**An example to copy**, as `.github/workflows/release.yml` in your mod's repository. On a `v*` tag it:

- downloads Longshot's builder for Linux, checks it against the release's `SHA256SUMS`, and checks your mod with it:
  [`mod check --types`](tools.md#check) (with TypeScript 7's `tsgo`) and [`mod test`](tools.md#test), whose tests run
  headless over the fake game. None of these needs the game or its files;
- checks the tag is `v` and `mod.toml`'s version;
- for a package release, packs the mod with [`mod pack`](tools.md#pack), attaches the `.lsmod` to the tag's GitHub
  release, and writes its URL and content hash on the run's summary page, ready to submit.

For a git release, delete the `package` job: there is nothing to build, and the `check` job still tells you the tag is
good before you submit it. Set `LONGSHOT_VERSION` to the Longshot release your mod is written for (its `api`), and
`MOD_DIR` to the mod's folder when it is not the repository's root. The actions are pinned by full commit id, and each
job's token gets only the permissions it needs.

```yaml
# .github/workflows/release.yml: check a Longshot mod on a v* tag, and (package releases) attach its .lsmod
name: release

on:
  push:
    tags: ["v*"]

permissions: {}

env:
  LONGSHOT_VERSION: v4.1.0   # the Longshot release whose builder checks and packs the mod
  MOD_DIR: .                 # the folder with mod.toml

jobs:
  check:
    runs-on: ubuntu-24.04
    permissions:
      contents: read
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7.2.0
        with:
          node-version: 24
      - name: TypeScript 7 (tsgo)
        run: npm install -g @typescript/native-preview
      - name: Longshot's builder
        run: |
          file="longshot-builder-$LONGSHOT_VERSION-linux-x64"
          base="https://releases.magicbean.dev/MagicBeanDev/Longshot/releases/download/$LONGSHOT_VERSION"
          mkdir -p "$RUNNER_TEMP/longshot" && cd "$RUNNER_TEMP/longshot"
          curl -fsSLO "$base/SHA256SUMS"
          curl -fsSLO "$base/$file"
          grep " $file\$" SHA256SUMS | sha256sum -c -
          chmod +x "$file" && mv "$file" longshot-builder
          echo "$PWD" >> "$GITHUB_PATH"
      - name: Check and test
        working-directory: ${{ env.MOD_DIR }}
        run: |
          longshot-builder mod check --types
          longshot-builder mod test
      - name: The tag is the version
        if: github.ref_type == 'tag'
        working-directory: ${{ env.MOD_DIR }}
        run: |
          version=$(longshot-builder --output json mod check | jq -r .result.version)
          if [ "v$version" != "$GITHUB_REF_NAME" ]; then
            echo "::error::the tag is $GITHUB_REF_NAME, but mod.toml's version is $version"
            exit 1
          fi

  # A package release only: delete this job for a git release.
  package:
    needs: check
    if: github.ref_type == 'tag'
    runs-on: ubuntu-24.04
    permissions:
      contents: write   # (to make the tag's release and attach the package)
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Longshot's builder
        run: |
          file="longshot-builder-$LONGSHOT_VERSION-linux-x64"
          base="https://releases.magicbean.dev/MagicBeanDev/Longshot/releases/download/$LONGSHOT_VERSION"
          mkdir -p "$RUNNER_TEMP/longshot" && cd "$RUNNER_TEMP/longshot"
          curl -fsSLO "$base/SHA256SUMS"
          curl -fsSLO "$base/$file"
          grep " $file\$" SHA256SUMS | sha256sum -c -
          chmod +x "$file" && mv "$file" longshot-builder
          echo "$PWD" >> "$GITHUB_PATH"
      - name: Pack and attach to the release
        working-directory: ${{ env.MOD_DIR }}
        env:
          GH_TOKEN: ${{ github.token }}
          GH_REPO: ${{ github.repository }}
        run: |
          longshot-builder --output json mod pack > "$RUNNER_TEMP/pack.json"
          package=$(jq -r .result.file "$RUNNER_TEMP/pack.json")
          hash=$(jq -r .result.sha256 "$RUNNER_TEMP/pack.json")
          tag="$GITHUB_REF_NAME"
          gh release view "$tag" > /dev/null 2>&1 ||
            gh release create "$tag" --verify-tag --title "$tag" --notes "Content hash: $hash"
          # (no --clobber: a file once submitted never changes)
          gh release upload "$tag" "$package"
          url="https://github.com/$GITHUB_REPOSITORY/releases/download/$tag/$(basename "$package")"
          {
            echo "### Submit this release"
            echo
            echo "- files: \`$url\`"
            echo "- sha256: \`$hash\`"
          } >> "$GITHUB_STEP_SUMMARY"
```

Notes:

- To check every push to `main` and every pull request too, so a problem shows long before a release, add
  `branches: ["main"]` beside `tags`, and `pull_request:` under `on:`. The tag's step and the `package` job run only
  for a tag.
- `longshot-builder` is the same program as `Longshot.exe` on your PC: the release's file, named
  `longshot-builder-<version>-linux-x64` ([a release's longshot-builder](../dev/setup.md#a-releases-longshot-builder)).
  It is about 225 MB; it needs nothing else installed.
- `mod check --types` runs in the mod's folder (`working-directory`): it writes the API's types into `types/` first,
  so they need not be committed.
- **GitLab CI** is the same steps in `.gitlab-ci.yml`: a job on a `v*` tag (`rules: - if: '$CI_COMMIT_TAG =~ /^v/'`)
  in an image with Node, `curl` and `jq` (`node:24`), running the builder and check steps above. To host a package
  there, upload it to the project's generic package registry and link it from the tag's release: its URL never
  changes, unlike a job's artifacts, which expire.
