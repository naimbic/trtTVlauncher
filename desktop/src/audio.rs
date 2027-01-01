//! Playing the recitation and the adhan. Online recordings are downloaded once into a cache
//! folder, then played from there (rodio + symphonia).

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

type Dec = Decoder<BufReader<File>>;

enum Msg {
    Ready { id: u64, dec: Dec, offset_ms: f64 },
    Failed { id: u64, why: String },
}

pub enum Event {
    Started(u64),
    Failed(u64, String),
}

pub struct Player {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    offset_ms: f64,
    next_id: u64,
    /// The load being waited for.
    pub loading: Option<u64>,
    pub current: Option<u64>,
    /// Download progress of the load being waited for, in percent (0..=100).
    pub progress: Arc<AtomicU32>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub volume: f32,
}

impl Player {
    pub fn new() -> Self {
        let (stream, handle) = match OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(_) => (None, None),
        };
        let (tx, rx) = channel();
        Player {
            _stream: stream,
            handle,
            sink: None,
            offset_ms: 0.0,
            next_id: 0,
            loading: None,
            current: None,
            progress: Arc::new(AtomicU32::new(0)),
            tx,
            rx,
            volume: 1.0,
        }
    }

    pub fn has_output(&self) -> bool {
        self.handle.is_some()
    }

    /// Starts loading `source` (a file path or an http(s) address) from `start_ms`.
    pub fn load(&mut self, source: &str, local_root: &Path, start_ms: f64) -> u64 {
        self.stop();
        self.next_id += 1;
        let id = self.next_id;
        self.loading = Some(id);
        self.progress.store(0, Ordering::Relaxed);
        let tx = self.tx.clone();
        let progress = self.progress.clone();
        let source = source.to_string();
        let root = local_root.to_path_buf();
        std::thread::spawn(move || {
            let result = (|| -> Result<(Dec, f64), String> {
                let path = if source.starts_with("http://") || source.starts_with("https://") {
                    download(&source, &progress)?
                } else {
                    root.join(&source)
                };
                let file = File::open(&path).map_err(|e| e.to_string())?;
                let mut dec = Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
                let mut offset = 0.0;
                if start_ms > 0.0 && dec.try_seek(Duration::from_millis(start_ms as u64)).is_ok() {
                    offset = start_ms;
                }
                Ok((dec, offset))
            })();
            let _ = match result {
                Ok((dec, offset_ms)) => tx.send(Msg::Ready { id, dec, offset_ms }),
                Err(why) => tx.send(Msg::Failed { id, why }),
            };
        });
        id
    }

    pub fn poll(&mut self) -> Option<Event> {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Ready { id, dec, offset_ms } => {
                    if self.loading != Some(id) {
                        continue;
                    }
                    self.loading = None;
                    let Some(handle) = &self.handle else {
                        return Some(Event::Failed(id, "no sound output".into()));
                    };
                    match Sink::try_new(handle) {
                        Ok(sink) => {
                            sink.set_volume(self.volume);
                            sink.append(dec);
                            self.sink = Some(sink);
                            self.offset_ms = offset_ms;
                            self.current = Some(id);
                            return Some(Event::Started(id));
                        }
                        Err(e) => return Some(Event::Failed(id, e.to_string())),
                    }
                }
                Msg::Failed { id, why } => {
                    if self.loading == Some(id) {
                        self.loading = None;
                        return Some(Event::Failed(id, why));
                    }
                }
            }
        }
        None
    }

    pub fn pos_ms(&self) -> f64 {
        self.sink.as_ref().map(|s| self.offset_ms + s.get_pos().as_secs_f64() * 1000.0).unwrap_or(0.0)
    }

    pub fn is_playing(&self) -> bool {
        self.sink.as_ref().map(|s| !s.is_paused() && !s.empty()).unwrap_or(false)
    }

    pub fn is_paused(&self) -> bool {
        self.sink.as_ref().map(|s| s.is_paused()).unwrap_or(false)
    }

    /// True once a started recording has played to its end.
    pub fn finished(&self) -> bool {
        self.sink.as_ref().map(|s| s.empty()).unwrap_or(false)
    }

    pub fn has_track(&self) -> bool {
        self.sink.is_some()
    }

    pub fn pause(&self) {
        if let Some(s) = &self.sink {
            s.pause();
        }
    }

    pub fn resume(&self) {
        if let Some(s) = &self.sink {
            s.play();
        }
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.loading = None;
        self.current = None;
    }
}

fn cache_name(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect()
}

/// Downloads `url` into the cache folder (once) and returns the file.
pub fn download(url: &str, progress: &AtomicU32) -> Result<PathBuf, String> {
    let dir = crate::config::cache_dir().join("audio");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(cache_name(url));
    if path.is_file() {
        progress.store(100, Ordering::Relaxed);
        return Ok(path);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(12))
        .build();
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let part = path.with_extension(format!("part{}", fastrand::u32(..)));
    let mut out = File::create(&part).map_err(|e| e.to_string())?;
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 64 * 1024];
    let mut got: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if total > 0 {
            progress.store(((got * 100) / total).min(99) as u32, Ordering::Relaxed);
        }
    }
    drop(out);
    if total > 0 && got < total {
        let _ = std::fs::remove_file(&part);
        return Err("download cut short".into());
    }
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    progress.store(100, Ordering::Relaxed);
    Ok(path)
}

#[cfg(test)]
mod reciter_tests {
    use super::*;
    /// Downloads each reciter's recording of a short surah and decodes it to the end, the way
    /// playback does: a recording that stops early or won't decode would stop the recitation.
    #[test]
    #[ignore]
    fn every_reciter_plays_to_the_end() {
        let dir = crate::assets::asset_dir();
        let mut report = Vec::new();
        for number in [112usize, 97] {
            let s = crate::assets::surah(&dir, number).expect("surah file");
            for (who, rec) in &s.audio {
                for (label, r) in [("main", Some(rec)), ("backup", rec.backup.as_deref())] {
                    let Some(r) = r else { continue };
                    let expected = r.times.last().map(|t| t.to).unwrap_or(0.0) / 1000.0;
                    let progress = AtomicU32::new(0);
                    let outcome = download(&r.file, &progress).and_then(|path| {
                        let dec = Decoder::new(BufReader::new(File::open(path).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())?;
                        let rate = dec.sample_rate() as f64;
                        let ch = dec.channels() as f64;
                        let n = dec.count() as f64;
                        Ok(n / rate / ch)
                    });
                    let line = match outcome {
                        Ok(secs) => format!("{number:>3} {who:<16} {label:<6} plays {secs:6.1}s (last aya ends {expected:6.1}s) {}",
                            if secs + 1.0 >= expected { "OK" } else { "STOPS EARLY" }),
                        Err(e) => format!("{number:>3} {who:<16} {label:<6} FAILS: {e}"),
                    };
                    println!("{line}");
                    report.push(line);
                }
            }
        }
        assert!(report.iter().all(|l| !l.contains("STOPS EARLY")), "a recording stops early");
    }
}
