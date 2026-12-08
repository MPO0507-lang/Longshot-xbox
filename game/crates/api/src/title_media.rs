//! The title screen's video and music (`longshot/title-screen`'s `setVideo` and `setMusic`): files served in place of
//! the game's while the game runs. The title plays one movie, [`VIDEO`] (a WebM of AV1, its pictures decoded by
//! `host/nn_video.c`), and its music is the stream [`MUSIC`] beside it; each is opened when the title starts playing
//! it, through the mods' layers (`longshot-game`'s `hos_mods_romfs`), which ask [`served`] first. So a change shows the
//! next time the title opens the file: set before the title shows, it is the title's from its start.
//!
//! The video is the mod's file as it is (checked to be a WebM of AV1). The music is the mod's Ogg Vorbis or WAV file
//! made the game's own stream format, on a thread of its own and kept in the cache (`modcache/title-screen/`, named by
//! the file's contents), so the next start with the same file makes nothing. Until it is made the game's music plays.
//! The game's stream says which format: 1 or 2 channels of DSP-ADPCM as `longshot/content`'s `sound` makes them
//! (`content::assets::bwav`, its channels and loop), or Opus (`content::assets::bwav::opus`, the title's in the game:
//! 6 channels, the music on the two of pan 0 and 1, encoded by the game's own libopus, `host_sys::opus`). The title
//! plays its Opus stream's first [`MUSIC_PREFETCH`] samples from the prefetch its event archive keeps (silence), which a
//! mod's file does not replace, so the music starts after them.
//!
//! Also the campaigns' own title screens (`[campaign.titleScreen]`), their files found at the start
//! ([`set_campaigns`]) for `showCampaign`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::services::host::AudioDecode;

/// The title's movie, as the game opens it (RomFS path).
pub const VIDEO: &str = "Event/Movie/Dm_Title_0005.webm";
/// The title's music: the stream its movie plays beside it.
pub const MUSIC: &str = "Sound/Resource/Stream/Dm_Title_0005.bwav";
/// The samples the title plays from its music's prefetch (`Sound/Resource/Event_Dm_Title_0005.bars.zs`, 1 s, silent)
/// before it goes on in the stream: a made Opus stream leaves them silent and its music starts after them.
pub const MUSIC_PREFETCH: usize = 49_152;
/// A music file read, at most (as `content.sound`'s).
pub const MUSIC_FILE_MAX: usize = 16 << 20;
/// A music file's samples, decoded, at most (128 MiB: about 11 minutes of 48 kHz stereo).
const MUSIC_PCM_MAX: usize = 128 << 20;
/// The cache's folder for made music, under the game folder's `modcache/`.
const CACHE: &str = "title-screen";
/// What a made file's name starts with: changed when the making changes, so an old one is not served.
const MADE_VERSION: &str = "music-3";
/// How much of a video's start holds its EBML header and track's codec ([`video_ok`]).
pub const VIDEO_HEAD: usize = 64 << 10;

/// A campaign's title screen files (`[campaign.titleScreen]`), each a host path, `None` for the game's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CampaignFiles {
    /// Its logo (a PNG).
    pub logo: Option<PathBuf>,
    /// Its video (a WebM).
    pub video: Option<PathBuf>,
    /// Its music (an Ogg Vorbis or WAV file).
    pub music: Option<PathBuf>,
}

impl CampaignFiles {
    /// Whether it has any file.
    #[must_use]
    pub fn any(&self) -> bool {
        self.logo.is_some() || self.video.is_some() || self.music.is_some()
    }
}

/// What is served now, and the music being made.
#[derive(Debug, Default)]
struct Served {
    /// The video served at [`VIDEO`].
    video: Option<PathBuf>,
    /// The made music served at [`MUSIC`].
    music: Option<PathBuf>,
    /// Bumped by each `set_music`: a making whose number is no longer this one is dropped.
    music_wanted: u64,
    /// The music asked for last (as named in the log), until a reset: being made, served, or failed.
    music_asked: Option<String>,
    /// The title opened the video, the music, since each was set (said once in the log).
    opened: [bool; 2],
}

/// Whether anything is served: [`served`]'s fast way out, every file open.
static LIVE: AtomicBool = AtomicBool::new(false);
static SERVED: Mutex<Served> =
    Mutex::new(Served { video: None, music: None, music_wanted: 0, music_asked: None, opened: [false; 2] });
static CAMPAIGNS: Mutex<Vec<(String, CampaignFiles)>> = Mutex::new(Vec::new());
/// The game folder's `modcache/` (`None` before the start: no music is made).
static CACHE_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn served_lock() -> std::sync::MutexGuard<'static, Served> {
    SERVED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn relive(s: &Served) {
    LIVE.store(s.video.is_some() || s.music.is_some(), Ordering::Release);
}

/// At the start: the cache folder music is made in, and the campaigns' title screens.
pub fn start(cache_dir: &Path, campaigns: Vec<(String, CampaignFiles)>) {
    *CACHE_DIR.lock().unwrap_or_else(PoisonError::into_inner) = Some(cache_dir.join(CACHE));
    set_campaigns(campaigns);
}

/// The campaigns' title screens, by campaign id (each campaign's files, at the start).
pub fn set_campaigns(campaigns: Vec<(String, CampaignFiles)>) {
    *CAMPAIGNS.lock().unwrap_or_else(PoisonError::into_inner) = campaigns;
}

/// The title screen files the campaign `id` declares (`None`: none, or no such campaign).
#[must_use]
pub fn campaign(id: &str) -> Option<CampaignFiles> {
    CAMPAIGNS.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(c, _)| c == id).map(|(_, f)| f.clone())
}

/// The host file to serve for the RomFS path `rel` in the layers' place (`hos_mods_romfs`): the title's video or its
/// made music, while set. Any thread; one atomic load when nothing is set.
#[must_use]
pub fn served(rel: &str) -> Option<PathBuf> {
    if !LIVE.load(Ordering::Acquire) {
        return None;
    }
    let rel = rel.trim_start_matches('/');
    let mut s = served_lock();
    let (i, file) = if rel.eq_ignore_ascii_case(VIDEO) {
        (0, s.video.clone()?)
    } else if rel.eq_ignore_ascii_case(MUSIC) {
        (1, s.music.clone()?)
    } else {
        return None;
    };
    if !std::mem::replace(&mut s.opened[i], true) {
        host_sys::log::info(&format!(
            "title screen: the title opens its {}: {}",
            ["video", "music"][i],
            file.display()
        ));
    }
    Some(file)
}

/// Whether `head` (a file's first bytes, [`VIDEO_HEAD`] are enough) starts a WebM whose video is AV1, as the game's
/// movies are: `Err` with why not. Only its EBML header's document type and a track's codec id are looked at.
pub fn video_ok(head: &[u8]) -> Result<(), String> {
    const EBML: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];
    let has = |needle: &[u8]| head.windows(needle.len()).any(|w| w == needle);
    if head.len() < 4 || head[..4] != EBML {
        return Err("not a WebM (no EBML header)".into());
    }
    // (DocType 0x4282, then its size byte, then "webm")
    if !has(&[0x42, 0x82, 0x84, b'w', b'e', b'b', b'm']) {
        return Err("an EBML file, but not a WebM (a Matroska .mkv is not taken: make it a .webm)".into());
    }
    if !has(b"V_AV1") {
        return Err("a WebM whose video is not AV1 (the title's movie is AV1: encode it with an AV1 encoder)".into());
    }
    Ok(())
}

/// The title's video from the next time the title opens it: `Some` a checked WebM (a host path), `None` the game's.
/// Whether it changed.
pub fn set_video(file: Option<PathBuf>) -> bool {
    let mut s = served_lock();
    if s.video == file {
        return false;
    }
    s.video = file;
    s.opened[0] = false;
    relive(&s);
    true
}

/// The game's stream that the title's music is: its first bytes (0x200: two channels' tables), from the RomFS.
fn game_stream_head() -> Option<Vec<u8>> {
    host_sys::romfs::head(&host_sys::romfs::case(MUSIC)?, 0x200)
}

/// Whether the game's title music can be replaced: `Err` with why not (the game's stream is not one
/// [`content::assets::bwav::from_sound`] can stand in for: in the game this was written for, 6 channels of another codec,
/// begun from a prefetch in `Sound/Resource/Event_Dm_Title_0005.bars.zs` that a replacement would have to match). A game
/// whose RomFS does not answer (the fake game) is let through: it makes no music.
pub fn music_replaceable() -> Result<(), String> {
    match game_stream_head() {
        Some(head) => music_kind(&head).map(|_| ()),
        None => Ok(()),
    }
}

/// The game's music stream's format, from its `head`.
enum Kind {
    Adpcm(content::assets::bwav::Stream),
    Opus(content::assets::bwav::opus::Stream),
}

fn music_kind(head: &[u8]) -> Result<Kind, String> {
    use content::assets::bwav;
    match bwav::channel(head, 0) {
        Some(c) if c.codec == bwav::opus::CODEC => bwav::opus::stream(MUSIC, head).map(Kind::Opus),
        _ => bwav::stream(MUSIC, head).map(Kind::Adpcm),
    }
}

/// A music file's made stream: `sound` (an Ogg Vorbis or WAV file's bytes) decoded and made the game's stream whose
/// `head` is given (its format and channels, its loop, 48 kHz).
pub fn make_music(sound: &[u8], head: &[u8], decoder: Option<&dyn AudioDecode>) -> Result<Vec<u8>, String> {
    use content::assets::bwav;
    let kind = music_kind(head)?;
    let pcm = crate::services::audio_mix::decode_whole(sound, MUSIC_PCM_MAX, decoder)?;
    let channels = usize::from(pcm.channels);
    match kind {
        Kind::Adpcm(stream) => bwav::from_sound(&pcm.samples, channels, pcm.rate, stream, "game"),
        Kind::Opus(stream) => {
            let at48 = bwav::resample(&pcm.samples, channels, pcm.rate).map_err(|e| e.to_string())?;
            let side =
                |c: usize| -> Vec<i16> { at48.iter().skip(c.min(channels - 1)).step_by(channels).copied().collect() };
            let (left, right) = (side(0), side(1));
            let mut encoder = |bits: u32| -> Result<Box<dyn bwav::opus::Encoder>, String> {
                Ok(Box::new(OpusEncoder(host_sys::opus::Encoder::new(bits)?)))
            };
            bwav::opus::write(&left, &right, &stream, MUSIC_PREFETCH, &mut encoder)
        }
    }
}

/// The game's libopus, as the Opus writer drives an encoder.
struct OpusEncoder(host_sys::opus::Encoder);
impl content::assets::bwav::opus::Encoder for OpusEncoder {
    fn encode(&mut self, frame: &[i16]) -> Result<(Vec<u8>, u32), String> {
        self.0.encode(frame)
    }
}

/// The made file's name for a music file's bytes: its contents' and the making's.
fn made_name(sound: &[u8]) -> String {
    format!("{MADE_VERSION}-{:08x}-{:x}.bwav", content::crc::crc32(sound), sound.len())
}

/// The title's music from the next time the title opens it: `Some((what, file))` an Ogg Vorbis or WAV file (named
/// `what` in the log), read and made the game's stream on a thread of its own (or found made in the cache), `None` the
/// game's. A making a later call replaced is dropped. Logs when it is served, or why not.
pub fn set_music(sound: Option<(String, PathBuf)>) {
    let wanted = {
        let mut s = served_lock();
        s.music_wanted += 1;
        s.music = None;
        s.music_asked = sound.as_ref().map(|(what, _)| what.clone());
        relive(&s);
        s.music_wanted
    };
    let Some((what, file)) = sound else { return };
    let Some(dir) = CACHE_DIR.lock().unwrap_or_else(PoisonError::into_inner).clone() else {
        host_sys::log::warn(&format!("title screen: {what}: no cache folder to make the music in: the game's plays"));
        return;
    };
    let spawned = std::thread::Builder::new().name("title music".into()).spawn(move || {
        let bytes = match read_capped(&file, MUSIC_FILE_MAX) {
            Ok(b) => b,
            Err(e) => {
                host_sys::log::warn(&format!("title screen: {what}: {e}: the game's music plays"));
                return;
            }
        };
        let made = dir.join(made_name(&bytes));
        let ready = if made.is_file() {
            Ok(())
        } else {
            let t0 = std::time::Instant::now();
            game_stream_head()
                .ok_or_else(|| format!("the game has no {MUSIC}"))
                .and_then(|head| make_music(&bytes, &head, Some(&crate::services::ogg::Ogg)))
                .and_then(|bwav| {
                    let tmp = made.with_extension("part");
                    std::fs::create_dir_all(&dir)
                        .and_then(|()| std::fs::write(&tmp, &bwav))
                        .and_then(|()| std::fs::rename(&tmp, &made))
                        .map_err(|e| format!("{} cannot be written: {e}", made.display()))
                })
                .map(|()| {
                    host_sys::log::info(&format!(
                        "title screen: {what} made the title's music stream in {:.1} s ({})",
                        t0.elapsed().as_secs_f64(),
                        made.display()
                    ));
                })
        };
        let mut s = served_lock();
        if s.music_wanted != wanted {
            return;
        }
        match ready {
            Ok(()) => {
                s.music = Some(made);
                s.opened[1] = false;
                relive(&s);
                host_sys::log::info(&format!("title screen: {what} is the title's music from its next start"));
            }
            Err(e) => host_sys::log::warn(&format!("title screen: {what}: {e}: the game's music plays")),
        }
    });
    if let Err(e) = spawned {
        host_sys::log::warn(&format!("title screen: the music's thread could not start: {e}"));
    }
}

/// A whole file of at most `limit` bytes.
fn read_capped(file: &Path, limit: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut out))
        .map_err(|e| format!("it cannot be read: {e}"))?;
    if out.len() > limit {
        return Err(format!("more than {} MB", limit >> 20));
    }
    Ok(out)
}

/// A file's first `n` bytes (fewer when it is shorter).
pub fn head_of(file: &Path, n: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| f.take(n as u64).read_to_end(&mut out))
        .map_err(|e| format!("it cannot be read: {e}"))?;
    Ok(out)
}

/// Whether the title's video or music is set (served now, or the music asked for).
#[must_use]
pub fn any_set() -> bool {
    let s = served_lock();
    s.video.is_some() || s.music_asked.is_some()
}

/// The music asked for last (as named in the log: the mod's file), `None` for the game's: the fake game's view, which
/// makes none.
#[must_use]
pub fn music_asked() -> Option<String> {
    served_lock().music_asked.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webm(codec: &[u8]) -> Vec<u8> {
        let mut v = vec![0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 0x01, 0x42, 0x82, 0x84];
        v.extend_from_slice(b"webm");
        v.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0x86, 0x81]);
        v.extend_from_slice(codec);
        v
    }

    #[test]
    fn a_video_is_a_webm_of_av1() {
        assert_eq!(video_ok(&webm(b"V_AV1")), Ok(()));
        assert!(video_ok(&webm(b"V_VP9")).unwrap_err().contains("not AV1"));
        let mut mkv = webm(b"V_AV1");
        mkv[12..16].copy_from_slice(b"matr");
        assert!(video_ok(&mkv).unwrap_err().contains("not a WebM"));
        assert!(video_ok(b"\0\0\0\x20ftypisom").unwrap_err().contains("no EBML"));
    }

    #[test]
    fn served_follows_what_is_set_in_any_case() {
        assert_eq!(served(VIDEO), None);
        assert!(set_video(Some(PathBuf::from("/c/title.webm"))));
        assert!(!set_video(Some(PathBuf::from("/c/title.webm"))), "the same: no change");
        assert_eq!(served("event/movie/dm_title_0005.WEBM"), Some(PathBuf::from("/c/title.webm")));
        assert_eq!(served("/Event/Movie/Dm_Title_0005.webm"), Some(PathBuf::from("/c/title.webm")));
        assert_eq!(served(MUSIC), None, "no music set");
        assert_eq!(served("Event/Movie/Other.webm"), None);
        set_video(None);
        assert_eq!(served(VIDEO), None);
        assert!(!any_set());
    }

    #[test]
    fn music_is_made_the_game_streams_shape() {
        // (a mono WAV of 0.1 s at 24 kHz, made a looping stereo stream: the game's, as a head of a two-channel one)
        let mut wav = Vec::new();
        let samples = 2400u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + samples * 2).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&[16, 0, 0, 0, 1, 0, 1, 0]);
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&[2, 0, 16, 0]);
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(samples * 2).to_le_bytes());
        for i in 0..samples {
            wav.extend_from_slice(&((i as i16 % 200) * 50).to_le_bytes());
        }
        let game = content::assets::bwav::write(&vec![0i16; 2 * 4800], 2, Some(0)).unwrap();
        let made = make_music(&wav, &game[..0x200.min(game.len())], None).unwrap();
        assert_eq!(content::assets::bwav::channels(&made), Some(2), "the game stream's channels");
        let c = content::assets::bwav::channel(&made, 0).unwrap();
        assert_eq!((c.rate, c.samples), (48_000, 4800), "resampled to 48 kHz");
        assert_ne!(c.loop_end, u32::MAX, "it loops, as the game's does");
        assert!(make_music(b"not a sound", &game[..0x200.min(game.len())], None).is_err());
        assert_eq!(made_name(&wav), made_name(&wav.clone()));
        assert_ne!(made_name(&wav), made_name(&wav[..wav.len() - 2]));
    }

    #[test]
    fn music_is_made_the_title_s_opus_stream_after_its_prefetch() {
        use content::assets::bwav;
        // (a stereo WAV of 0.5 s at 48 kHz: left 1000, right -2000; the game's stream a head of 6 Opus channels of 3 s)
        let frames = 24_000u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + frames * 4).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&[16, 0, 0, 0, 1, 0, 2, 0]);
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&192_000u32.to_le_bytes());
        wav.extend_from_slice(&[4, 0, 16, 0]);
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(frames * 4).to_le_bytes());
        for _ in 0..frames {
            wav.extend_from_slice(&1000i16.to_le_bytes());
            wav.extend_from_slice(&(-2000i16).to_le_bytes());
        }
        let mut head = vec![0u8; 0x200];
        head[..4].copy_from_slice(b"BWAV");
        head[4..6].copy_from_slice(&0xFEFFu16.to_le_bytes());
        head[8..12].copy_from_slice(&0x246F_0C05u32.to_le_bytes());
        head[0x0e] = 6;
        for c in 0..6 {
            let h = 0x10 + c * 0x4c;
            head[h] = 2;
            head[h + 2] = c as u8;
            head[h + 4..h + 8].copy_from_slice(&48_000u32.to_le_bytes());
            head[h + 8..h + 12].copy_from_slice(&144_000u32.to_le_bytes());
            head[h + 0x3c..h + 0x40].copy_from_slice(&u32::MAX.to_le_bytes());
            // (each channel's data where the game's is, 0x2000 bytes apart: the made stream's are there too)
            for o in [0x30, 0x34] {
                head[h + o..h + o + 4].copy_from_slice(&(0x200 + 0x2000 * c as u32).to_le_bytes());
            }
        }
        let made = make_music(&wav, &head, None).unwrap();
        for c in 0..6 {
            assert_eq!(bwav::channel(&made, c).unwrap().offset, 0x200 + 0x2000 * c as u32, "channel {c} at the game's");
        }
        assert_eq!(bwav::crc_of(&made), Some(0x246F_0C05), "the game's CRC field, which ties it to the prefetch");
        assert_eq!(bwav::channels(&made), Some(6));
        // (the stand-in encoder's packets carry each frame's peak: silence through the prefetch, then the music)
        let peaks = |c| bwav::opus::packets(&made, c).unwrap().iter().map(|(r, _)| *r).collect::<Vec<u32>>();
        let first = MUSIC_PREFETCH.div_ceil(960);
        let left = peaks(0);
        assert!(left[..MUSIC_PREFETCH / 960].iter().all(|&p| p == 0), "silent through the prefetch");
        assert_eq!(left[first], 1000);
        assert_eq!(peaks(1)[first], 2000);
        assert!(peaks(4).iter().all(|&p| p == 0), "the other channels silent");
    }
}
