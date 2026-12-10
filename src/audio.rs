//! Звук: декодирование Media Foundation (mp3, m4a, aac, flac, wav, wma) -> эквалайзер -> waveOut.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use matrix_player::app::Audio;
use matrix_player::dsp::Equalizer;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

type H = *mut c_void;
type HR = i32;

#[repr(C)] struct Guid(u32, u16, u16, [u8; 8]);
#[repr(C)] struct PropVariant { vt: u16, r1: u16, r2: u16, r3: u16, value: i64, extra: i64 }
#[repr(C)] struct WaveFormat { tag: u16, channels: u16, rate: u32, bytes: u32, align: u16, bits: u16, extra: u16 }
#[repr(C)] struct WaveHdr { data: *mut u8, len: u32, recorded: u32, user: usize, flags: u32, loops: u32, next: H, reserved: usize }

const MAJOR_TYPE: Guid = Guid(0x48eba18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]);
const SUBTYPE: Guid = Guid(0xf7e34c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]);
const TYPE_AUDIO: Guid = Guid(0x73647561, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
const FORMAT_PCM: Guid = Guid(0x00000001, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
const BITS: Guid = Guid(0xf2deb57f, 0x40fa, 0x4764, [0xaa, 0x33, 0xed, 0x4f, 0x2d, 0x1f, 0xf6, 0x69]);
const CHANNELS: Guid = Guid(0x37e48bf5, 0x645e, 0x4c5b, [0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69, 0x6a]);
const RATE: Guid = Guid(0x5faeeae7, 0x0290, 0x4c31, [0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d, 0xba]);
const DURATION: Guid = Guid(0x6c990d33, 0xbb8e, 0x477a, [0x85, 0x98, 0x0d, 0x5d, 0x96, 0xfc, 0xd8, 0x8a]);
const GUID_NULL: Guid = Guid(0, 0, 0, [0; 8]);

const FIRST_AUDIO: u32 = 0xFFFF_FFFD;
const ALL_STREAMS: u32 = 0xFFFF_FFFE;
const SOURCE: u32 = 0xFFFF_FFFF;

#[cfg_attr(windows, link(name = "ole32"))]
extern "system" { fn CoInitializeEx(reserved: H, flags: u32) -> HR; }
#[cfg_attr(windows, link(name = "mfplat"))]
extern "system" {
    fn MFStartup(version: u32, flags: u32) -> HR;
    fn MFCreateMediaType(out: *mut H) -> HR;
}
#[cfg_attr(windows, link(name = "mfreadwrite"))]
extern "system" { fn MFCreateSourceReaderFromURL(url: *const u16, attributes: H, out: *mut H) -> HR; }
#[cfg_attr(windows, link(name = "winmm"))]
extern "system" {
    fn waveOutOpen(out: *mut H, device: u32, format: *const WaveFormat, callback: usize, instance: usize, flags: u32) -> u32;
    fn waveOutPrepareHeader(h: H, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutUnprepareHeader(h: H, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutWrite(h: H, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutPause(h: H) -> u32;
    fn waveOutRestart(h: H) -> u32;
    fn waveOutReset(h: H) -> u32;
    fn waveOutClose(h: H) -> u32;
}

/// Метод COM-объекта по номеру в таблице.
unsafe fn method<F: Copy>(obj: H, index: usize) -> F {
    let table = *(obj as *const *const usize);
    std::mem::transmute_copy(&*table.add(index))
}

struct Com(H);
impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { method::<unsafe extern "system" fn(H) -> u32>(self.0, 2)(self.0) };
        }
    }
}

struct Decoder { reader: Com, rate: u32, channels: u32, length: u32, pending: Vec<i16>, pending_ms: u32, eof: bool }

impl Decoder {
    unsafe fn open(path: &Path) -> Option<Decoder> {
        let url: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let mut raw = null_mut();
        if MFCreateSourceReaderFromURL(url.as_ptr(), null_mut(), &mut raw) < 0 {
            return None;
        }
        let reader = Com(raw);
        let select: unsafe extern "system" fn(H, u32, i32) -> HR = method(raw, 4);
        select(raw, ALL_STREAMS, 0);
        if select(raw, FIRST_AUDIO, 1) < 0 {
            return None;
        }
        let mut t = null_mut();
        if MFCreateMediaType(&mut t) < 0 {
            return None;
        }
        let wanted = Com(t);
        let set_guid: unsafe extern "system" fn(H, *const Guid, *const Guid) -> HR = method(t, 24);
        let set_u32: unsafe extern "system" fn(H, *const Guid, u32) -> HR = method(t, 21);
        set_guid(t, &MAJOR_TYPE, &TYPE_AUDIO);
        set_guid(t, &SUBTYPE, &FORMAT_PCM);
        set_u32(t, &BITS, 16);
        let set_type: unsafe extern "system" fn(H, u32, *mut u32, H) -> HR = method(raw, 7);
        if set_type(raw, FIRST_AUDIO, null_mut(), wanted.0) < 0 {
            return None;
        }
        let mut actual = null_mut();
        let current: unsafe extern "system" fn(H, u32, *mut H) -> HR = method(raw, 6);
        if current(raw, FIRST_AUDIO, &mut actual) < 0 {
            return None;
        }
        let actual = Com(actual);
        let get_u32: unsafe extern "system" fn(H, *const Guid, *mut u32) -> HR = method(actual.0, 7);
        let (mut rate, mut channels) = (0, 0);
        get_u32(actual.0, &RATE, &mut rate);
        get_u32(actual.0, &CHANNELS, &mut channels);
        if rate == 0 || channels == 0 {
            return None;
        }
        let mut v: PropVariant = std::mem::zeroed();
        let attribute: unsafe extern "system" fn(H, u32, *const Guid, *mut PropVariant) -> HR = method(raw, 12);
        let length = if attribute(raw, SOURCE, &DURATION, &mut v) >= 0 { (v.value / 10_000) as u32 } else { 0 };
        Some(Decoder { reader, rate, channels, length, pending: Vec::new(), pending_ms: 0, eof: false })
    }

    unsafe fn read(&mut self) {
        let r = self.reader.0;
        let read: unsafe extern "system" fn(H, u32, u32, *mut u32, *mut u32, *mut i64, *mut H) -> HR = method(r, 9);
        let (mut index, mut flags, mut time, mut sample) = (0, 0, 0i64, null_mut());
        if read(r, FIRST_AUDIO, 0, &mut index, &mut flags, &mut time, &mut sample) < 0 {
            self.eof = true;
            return;
        }
        let sample = Com(sample);
        // 1 — ошибка, 2 — конец потока
        if flags & 3 != 0 {
            self.eof = true;
        }
        if sample.0.is_null() {
            return;
        }
        let join: unsafe extern "system" fn(H, *mut H) -> HR = method(sample.0, 41);
        let mut buffer = null_mut();
        if join(sample.0, &mut buffer) < 0 {
            return;
        }
        let buffer = Com(buffer);
        let lock: unsafe extern "system" fn(H, *mut *mut u8, *mut u32, *mut u32) -> HR = method(buffer.0, 3);
        let unlock: unsafe extern "system" fn(H) -> HR = method(buffer.0, 4);
        let (mut data, mut max, mut len) = (null_mut(), 0, 0);
        if lock(buffer.0, &mut data, &mut max, &mut len) < 0 {
            return;
        }
        if self.pending.is_empty() {
            self.pending_ms = (time.max(0) / 10_000) as u32;
        }
        let bytes = std::slice::from_raw_parts(data, len as usize);
        self.pending.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
        unlock(buffer.0);
    }

    /// Очередной кусок примерно на 40 мс: (отсчёты, время начала).
    unsafe fn chunk(&mut self) -> Option<(Vec<i16>, u32)> {
        let want = (self.rate / 25 * self.channels) as usize;
        while self.pending.len() < want && !self.eof {
            self.read();
        }
        if self.pending.is_empty() {
            return None;
        }
        let n = want.min(self.pending.len());
        let out: Vec<i16> = self.pending.drain(..n).collect();
        let start = self.pending_ms;
        self.pending_ms += (n as u64 * 1000 / (self.rate * self.channels) as u64) as u32;
        Some((out, start))
    }

    unsafe fn seek(&mut self, ms: u32) {
        let v = PropVariant { vt: 20, r1: 0, r2: 0, r3: 0, value: ms as i64 * 10_000, extra: 0 };
        let set: unsafe extern "system" fn(H, *const Guid, *const PropVariant) -> HR = method(self.reader.0, 8);
        set(self.reader.0, &GUID_NULL, &v);
        self.pending.clear();
        self.eof = false;
    }
}

struct Block { hdr: WaveHdr, _data: Vec<i16>, start: u32, level: f32 }

struct Track { decoder: Decoder, out: H, eq: Equalizer, blocks: VecDeque<Box<Block>> }

const HDR: u32 = std::mem::size_of::<WaveHdr>() as u32;

impl Track {
    unsafe fn open(path: &Path) -> Option<Track> {
        let decoder = Decoder::open(path)?;
        let align = decoder.channels as u16 * 2;
        let f = WaveFormat { tag: 1, channels: decoder.channels as u16, rate: decoder.rate, bytes: decoder.rate * align as u32, align, bits: 16, extra: 0 };
        let mut out = null_mut();
        if waveOutOpen(&mut out, u32::MAX, &f, 0, 0, 0) != 0 {
            return None;
        }
        waveOutPause(out);
        let eq = Equalizer::new(decoder.rate, decoder.channels as usize);
        Some(Track { decoder, out, eq, blocks: VecDeque::new() })
    }

    unsafe fn fill(&mut self, volume: u32) {
        while self.blocks.front().is_some_and(|b| std::ptr::read_volatile(&b.hdr.flags) & 1 != 0) {
            if let Some(mut b) = self.blocks.pop_front() {
                waveOutUnprepareHeader(self.out, &mut b.hdr, HDR);
            }
        }
        while self.blocks.len() < 5 {
            let Some((mut data, start)) = self.decoder.chunk() else { break };
            let level = self.eq.process(&mut data, volume);
            let hdr = WaveHdr { data: data.as_mut_ptr() as *mut u8, len: data.len() as u32 * 2, recorded: 0, user: 0, flags: 0, loops: 0, next: null_mut(), reserved: 0 };
            let mut b = Box::new(Block { hdr, _data: data, start, level });
            if waveOutPrepareHeader(self.out, &mut b.hdr, HDR) != 0 || waveOutWrite(self.out, &mut b.hdr, HDR) != 0 {
                self.decoder.eof = true;
                break;
            }
            self.blocks.push_back(b);
        }
    }

    unsafe fn flush(&mut self) {
        waveOutReset(self.out);
        for mut b in self.blocks.drain(..) {
            waveOutUnprepareHeader(self.out, &mut b.hdr, HDR);
        }
    }
}

impl Drop for Track {
    fn drop(&mut self) {
        unsafe {
            self.flush();
            waveOutClose(self.out);
        }
    }
}

enum Msg { Load(PathBuf, Sender<Option<u32>>), Play, Pause, Seek(u32, bool), Volume(u32), Eq([i8; 10]) }

#[derive(Default)]
struct Status { position: AtomicU32, level: AtomicU32, finished: AtomicBool }

unsafe fn engine(rx: Receiver<Msg>, st: Arc<Status>) {
    CoInitializeEx(null_mut(), 0);
    MFStartup(0x0002_0070, 0);
    let mut track: Option<Track> = None;
    let (mut playing, mut volume, mut gains) = (false, 80, [0i8; 10]);
    loop {
        let wait = if playing { 10 } else { 200 };
        match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(Msg::Load(path, reply)) => {
                // прежний трек закрываем до открытия нового
                drop(track.take());
                playing = false;
                st.finished.store(false, SeqCst);
                st.position.store(0, SeqCst);
                track = Track::open(&path);
                if let Some(t) = track.as_mut() {
                    t.eq.set(&gains);
                }
                let _ = reply.send(track.as_ref().map(|t| t.decoder.length));
            }
            Ok(Msg::Play) => if let Some(t) = track.as_mut() {
                playing = true;
                t.fill(volume);
                waveOutRestart(t.out);
            },
            Ok(Msg::Pause) => if let Some(t) = track.as_mut() {
                playing = false;
                waveOutPause(t.out);
            },
            Ok(Msg::Seek(ms, play)) => if let Some(t) = track.as_mut() {
                t.flush();
                waveOutPause(t.out);
                t.decoder.seek(ms);
                st.position.store(ms, SeqCst);
                st.finished.store(false, SeqCst);
                playing = play;
                t.fill(volume);
                if play {
                    waveOutRestart(t.out);
                }
            },
            Ok(Msg::Volume(v)) => volume = v,
            Ok(Msg::Eq(g)) => {
                gains = g;
                if let Some(t) = track.as_mut() {
                    t.eq.set(&gains);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let mut level = 0.0;
        if let (true, Some(t)) = (playing, track.as_mut()) {
            t.fill(volume);
            match t.blocks.front() {
                Some(b) => {
                    st.position.store(b.start, SeqCst);
                    level = b.level;
                }
                None if t.decoder.eof => {
                    playing = false;
                    st.finished.store(true, SeqCst);
                }
                None => {}
            }
        }
        st.level.store(f32::to_bits(level), SeqCst);
    }
}

pub struct Engine { tx: Sender<Msg>, status: Arc<Status>, length: u32 }

impl Engine {
    pub fn start() -> Engine {
        let (tx, rx) = channel();
        let status = Arc::new(Status::default());
        let shared = status.clone();
        std::thread::spawn(move || unsafe { engine(rx, shared) });
        Engine { tx, status, length: 0 }
    }
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }
}

impl Audio for Engine {
    fn load(&mut self, path: &Path) -> bool {
        let (tx, rx) = channel();
        self.send(Msg::Load(path.to_path_buf(), tx));
        let result = rx.recv_timeout(Duration::from_secs(8)).ok().flatten();
        self.length = result.unwrap_or(0);
        result.is_some()
    }
    fn play(&mut self) { self.send(Msg::Play); }
    fn pause(&mut self) { self.send(Msg::Pause); }
    fn seek(&mut self, ms: u32, playing: bool) {
        self.status.position.store(ms, SeqCst);
        self.status.finished.store(false, SeqCst);
        self.send(Msg::Seek(ms, playing));
    }
    fn position(&mut self) -> u32 { self.status.position.load(SeqCst) }
    fn length(&mut self) -> u32 { self.length }
    fn finished(&mut self) -> bool { self.status.finished.swap(false, SeqCst) }
    fn volume(&mut self, v: u32) { self.send(Msg::Volume(v)); }
    fn level(&mut self) -> f32 { f32::from_bits(self.status.level.load(SeqCst)) }
    fn equalizer(&mut self, g: [i8; 10]) { self.send(Msg::Eq(g)); }
}
