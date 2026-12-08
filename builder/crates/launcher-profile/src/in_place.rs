//! A file written in place, never a new one moved over it: a confined game's sandbox grants the files it was given
//! (Landlock and the Windows grant bind the file itself), and one moved over it would be refused to the game for the
//! rest of its run. What it held is read first and put back when the new bytes do not all land, so a write that fails
//! part way leaves the file as it was, never part of each: a reader of `profile.json`, `trust.json` or `settings.toml`
//! would take nothing from a mix. The game's (`api::disk::OsDisk`), the mod tools' and the builder's writes of a
//! profile's files are these.

use std::path::Path;

/// A file opened to be written in place ([`replace_in_place`]): its bytes read and written from a place, cut to a
/// length, and kept on the disk.
pub trait InPlace: std::io::Read + std::io::Write + std::io::Seek {
    /// Cut (or grown) to `len` bytes.
    ///
    /// # Errors
    /// The system's, when it could not be.
    fn cut(&mut self, len: u64) -> std::io::Result<()>;
    /// On the disk.
    ///
    /// # Errors
    /// The system's, when it could not be.
    fn sync(&mut self) -> std::io::Result<()>;
}

impl InPlace for std::fs::File {
    fn cut(&mut self, len: u64) -> std::io::Result<()> {
        self.set_len(len)
    }
    fn sync(&mut self) -> std::io::Result<()> {
        self.sync_all()
    }
}

/// `f`'s bytes replaced by `data` in place: written over from its start, cut to their length, and on the disk before
/// it says so (the trust file holds the player's answers). When they do not all land (a write, the cut or the sync
/// fails part way), what it held is put back, so a failure leaves the file as it was, not part of each. Only that
/// failing too leaves it otherwise; a reader of a trust file or a list then finds no list in it and takes nothing from
/// it. A file whose bytes cannot be read first is not written.
///
/// # Errors
/// The first failure: the old bytes' read, or the new bytes' write, cut or sync (what it held then put back). When
/// putting it back fails too, the error says so, with that failure beside the first: the file may then be neither.
pub fn replace_in_place(f: &mut impl InPlace, data: &[u8]) -> std::io::Result<()> {
    let mut old = Vec::new();
    f.read_to_end(&mut old)?;
    let Err(e) = put_in_place(f, data) else { return Ok(()) };
    match put_in_place(f, &old) {
        Ok(()) => Err(e),
        Err(back) => Err(std::io::Error::new(
            e.kind(),
            format!("{e}; what the file held could not be put back ({back}): it may be part old, part new"),
        )),
    }
}

/// `bytes` written over `f` from its start, it cut to their length and synced.
fn put_in_place(f: &mut impl InPlace, bytes: &[u8]) -> std::io::Result<()> {
    f.seek(std::io::SeekFrom::Start(0))?;
    f.write_all(bytes)?;
    f.flush()?;
    f.cut(bytes.len() as u64)?;
    f.sync()
}

/// The file at `path` opened to be read and written: `make` false, one there only, never made (a sandbox may let a
/// program write a file it names and make none); `make` true, a new one only (`create_new`) ([`write_file_in_place`]).
///
/// # Errors
/// The system's: not there (`make` false), already there (`make` true), or it could not be opened.
pub fn open_in_place(path: &Path, make: bool) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).create_new(make).open(path)
}

/// `path` written in place with `data` ([`replace_in_place`]): the file there opened, or made when there is none, and
/// a file this write made taken away again when it fails, so a failure leaves no file where there was none.
///
/// # Errors
/// The file could not be opened or made, or `data` did not all land (the file then as it was).
pub fn write_file_in_place(path: &Path, data: &[u8]) -> std::io::Result<()> {
    write_file_in_place_by(path, data, open_in_place)
}

/// [`write_file_in_place`] with the file opened by `open` ([`open_in_place`]'s arguments): a test's file that fails.
///
/// # Errors
/// As [`write_file_in_place`].
pub fn write_file_in_place_by<F: InPlace>(
    path: &Path,
    data: &[u8],
    mut open: impl FnMut(&Path, bool) -> std::io::Result<F>,
) -> std::io::Result<()> {
    // (the file there opened first, never asked to be made. Made by this write only when it was not there, as the open
    // that made it says, never a look before it, which another program's file made in between would make wrong; one
    // made in between is opened as theirs)
    let (mut f, made) = match open(path, false) {
        Ok(f) => (f, false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match open(path, true) {
            Ok(f) => (f, true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (open(path, false)?, false),
            Err(e) => return Err(e),
        },
        Err(e) => return Err(e),
    };
    let Err(e) = replace_in_place(&mut f, data) else { return Ok(()) };
    // (a file this write made goes again: no empty one is left where there was none)
    drop(f);
    if made {
        let _ = std::fs::remove_file(path);
    }
    Err(e)
}
