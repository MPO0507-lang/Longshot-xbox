//! A git release fetched without git: the `.tar.gz` of the commit that its host serves (GitHub, GitLab, Codeberg,
//! Forgejo), downloaded like a package and unpacked into a folder, so a player needs no git to install a mod released
//! as a commit. Nothing is trusted for it: the install checks the files' content hash against the release's, as for
//! any fetch, and goes on to git when the archive is not the commit's files (a repository whose `.gitattributes`
//! leaves files out of archives or rewrites them, Git LFS files) or the host serves none.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::ops::OpError;
use crate::sources::MOD_MAX;

/// The hosts whose archive of a commit is known, and how each names it.
#[derive(Clone, Copy)]
enum Host {
    /// `https://github.com/<owner>/<repo>/archive/<commit>.tar.gz`.
    GitHub,
    /// `https://<host>/<group>/.../<repo>/-/archive/<commit>/<repo>-<commit>.tar.gz`.
    GitLab,
    /// Forgejo and Gitea, through the API: `https://<host>/api/v1/repos/<owner>/<repo>/archive/<commit>.tar.gz` (the
    /// web page's own `/<owner>/<repo>/archive/...` is not served by every instance: git.magicbean.dev answers 404).
    Forgejo,
}

fn host(name: &str) -> Option<Host> {
    match name {
        "github.com" => Some(Host::GitHub),
        "gitlab.com" => Some(Host::GitLab),
        "codeberg.org" | "git.magicbean.dev" => Some(Host::Forgejo),
        _ => None,
    }
}

/// The URL of the archive of `commit` (a full commit id) of the git repository `git_url`, when its host is one whose
/// archives are known (`None`: fetch it with git).
#[must_use]
pub fn url(git_url: &str, commit: &str) -> Option<String> {
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    if !(commit.len() == 40 || commit.len() == 64) || !commit.chars().all(hex) {
        return None;
    }
    if !crate::net::https_ok(git_url) {
        return None;
    }
    let rest = git_url.strip_prefix("https://")?;
    // (no user, port, query or fragment: a plain address on the host's own web server)
    if rest.contains(['@', '?', '#', '%']) {
        return None;
    }
    let (name, path) = rest.split_once('/')?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let parts: Vec<&str> = path.split('/').collect();
    let ok = |p: &&str| !p.is_empty() && *p != "." && *p != ".." && p.chars().all(|c| c.is_ascii_graphic());
    if parts.len() < 2 || !parts.iter().all(ok) {
        return None;
    }
    let name = name.to_ascii_lowercase();
    match host(&name)? {
        Host::GitHub if parts.len() == 2 => {
            Some(format!("https://{name}/{}/{}/archive/{commit}.tar.gz", parts[0], parts[1]))
        }
        Host::Forgejo if parts.len() == 2 => {
            Some(format!("https://{name}/api/v1/repos/{}/{}/archive/{commit}.tar.gz", parts[0], parts[1]))
        }
        Host::GitLab => {
            let repo = parts[parts.len() - 1];
            Some(format!("https://{name}/{path}/-/archive/{commit}/{repo}-{commit}.tar.gz"))
        }
        Host::GitHub | Host::Forgejo => None,
    }
}

fn bad(why: impl std::fmt::Display) -> OpError {
    OpError::new("failed", format!("not an archive of the commit: {why}"))
}

/// The `.tar.gz` `bytes` unpacked into `into` (a new folder); the folder that holds the commit's files (the archive's
/// one top folder). Files and folders only, each named inside it ([`build_core::fsx::relative_ok`]), at most
/// [`MOD_MAX`] bytes together; a symbolic link is written as a file holding its target, as git checks one out with
/// `core.symlinks` off; dot files and folders are left out (no mod ships one).
pub fn unpack(bytes: &[u8], into: &Path) -> Result<PathBuf, OpError> {
    let io = |e: std::io::Error| bad(e);
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    let mut top: Option<String> = None;
    let mut total = 0u64;
    for entry in tar.entries().map_err(io)? {
        let mut entry = entry.map_err(io)?;
        let kind = entry.header().entry_type();
        if matches!(kind, tar::EntryType::XGlobalHeader | tar::EntryType::XHeader) {
            continue;
        }
        let name = String::from_utf8(entry.path_bytes().into_owned()).map_err(|_| bad("a name that is not UTF-8"))?;
        let name = name.trim_end_matches('/');
        let (first, rel) = name.split_once('/').unwrap_or((name, ""));
        if !build_core::fsx::relative_ok(first) {
            return Err(bad(format!("an entry named {name}")));
        }
        match &top {
            Some(t) if t != first => return Err(bad("more than one top folder")),
            Some(_) => {}
            None => top = Some(first.to_owned()),
        }
        if rel.is_empty() {
            continue;
        }
        if !build_core::fsx::relative_ok(rel) || rel.split('/').count() > crate::files::DEPTH_MAX {
            return Err(bad(format!("an entry named {name}")));
        }
        if rel.split('/').any(|p| p.starts_with('.')) {
            continue;
        }
        let path = into.join(first).join(rel);
        let data = match kind {
            tar::EntryType::Directory => {
                std::fs::create_dir_all(&path).map_err(io)?;
                continue;
            }
            tar::EntryType::Regular | tar::EntryType::Continuous => {
                let mut b = Vec::new();
                (&mut entry).take(MOD_MAX.saturating_sub(total).saturating_add(1)).read_to_end(&mut b).map_err(io)?;
                b
            }
            tar::EntryType::Symlink => {
                let target = entry.link_name_bytes().ok_or_else(|| bad(format!("{name}: a link with no target")))?;
                target.into_owned()
            }
            _ => return Err(bad(format!("{name}: neither a file nor a folder"))),
        };
        total = total.saturating_add(data.len() as u64);
        if total > MOD_MAX {
            return Err(OpError::new("failed", format!("the archive holds more than {MOD_MAX} bytes")));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        std::fs::write(&path, data).map_err(io)?;
    }
    let top = top.ok_or_else(|| bad("it is empty"))?;
    let dir = into.join(top);
    std::fs::create_dir_all(&dir).map_err(io)?;
    Ok(dir)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{unpack, url};
    use crate::testing::Scratch;

    /// A `.tar.gz` of `entries` (a name; `Some` a file's bytes, `None` a folder), as a host's archive lays one out.
    pub(crate) fn targz(entries: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (name, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_mode(0o644);
            match data {
                Some(d) => {
                    h.set_entry_type(tar::EntryType::Regular);
                    h.set_size(d.len() as u64);
                    b.append_data(&mut h, name, *d).unwrap();
                }
                None => {
                    h.set_entry_type(tar::EntryType::Directory);
                    h.set_size(0);
                    b.append_data(&mut h, name, &[][..]).unwrap();
                }
            }
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn each_known_host_names_its_archive_and_others_none() {
        let c = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            url("https://github.com/o/r.git", c).as_deref(),
            Some(format!("https://github.com/o/r/archive/{c}.tar.gz").as_str())
        );
        assert_eq!(
            url("https://GitHub.com/o/r/", c).as_deref(),
            Some(format!("https://github.com/o/r/archive/{c}.tar.gz").as_str())
        );
        assert_eq!(
            url("https://gitlab.com/g/sub/r.git", c).as_deref(),
            Some(format!("https://gitlab.com/g/sub/r/-/archive/{c}/r-{c}.tar.gz").as_str())
        );
        assert_eq!(
            url("https://codeberg.org/o/r", c).as_deref(),
            Some(format!("https://codeberg.org/api/v1/repos/o/r/archive/{c}.tar.gz").as_str())
        );
        assert_eq!(
            url("https://git.magicbean.dev/HumanBean/Demo.git", c).as_deref(),
            Some(format!("https://git.magicbean.dev/api/v1/repos/HumanBean/Demo/archive/{c}.tar.gz").as_str())
        );
        for (git, commit) in [
            ("https://forge.example/o/r.git", c),
            ("ssh://git@github.com/o/r.git", c),
            ("git@github.com:o/r.git", c),
            ("http://github.com/o/r.git", c),
            ("https://github.com/o/r/tree/main", c),
            ("https://github.com/o", c),
            ("https://github.com/o/../r", c),
            ("https://user@github.com/o/r", c),
            ("https://github.com/o/r?x=1", c),
            ("https://github.com/o/r", "v1.0.0"),
            ("https://github.com/o/r", "0123456"),
        ] {
            assert_eq!(url(git, commit), None, "{git} {commit}");
        }
    }

    #[test]
    fn an_archive_unpacks_its_top_folder_and_refuses_what_leaves_it() {
        let s = Scratch::new("archive-unpack");
        let ok = targz(&[
            ("r-1/", None),
            ("r-1/mod.toml", Some(b"id = 1")),
            ("r-1/src/main.ts", Some(b"x")),
            ("r-1/.github/ci.yml", Some(b"y")),
        ]);
        let top = unpack(&ok, &s.path().join("a")).unwrap();
        assert_eq!(top, s.path().join("a").join("r-1"));
        assert_eq!(std::fs::read(top.join("src/main.ts")).unwrap(), b"x");
        assert!(!top.join(".github").exists(), "dot folders left out");

        // (the tar crate's builder refuses `..` itself: the name is written into the header by hand)
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Regular);
        h.set_size(1);
        h.as_gnu_mut().unwrap().name[..12].copy_from_slice(b"r-1/../evil\0");
        h.set_cksum();
        let mut raw = Vec::new();
        raw.extend_from_slice(h.as_bytes());
        raw.extend_from_slice(&[b'e'; 512]);
        raw.extend_from_slice(&[0; 1024]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &raw).unwrap();
        let out = s.path().join("b");
        assert!(unpack(&gz.finish().unwrap(), &out).is_err());
        assert!(!s.path().join("evil").exists() && !out.join("evil").exists());

        let two = targz(&[("a/mod.toml", Some(b"1")), ("b/mod.toml", Some(b"2"))]);
        assert!(unpack(&two, &s.path().join("c")).is_err(), "two top folders");
        assert!(unpack(b"not gzip", &s.path().join("d")).is_err());
    }
}
