//! LG webOS TV remote, following the `tv` script: the TV's websocket API (wss :3001, then ws
//! :3000), pairing with a saved client key, Wake-on-LAN, the adhan on the TV, opening the home
//! app when the TV turns on, and the PS5 play limit.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const APP_ID: &str = "ma.trtdigital.tvhome";
pub const PS5_APP: &str = "com.webos.app.hdmi1";
pub const LIVE_APP: &str = "com.webos.app.livetv";

const PERMISSIONS: [&str; 17] = [
    "LAUNCH", "LAUNCH_WEBAPP", "APP_TO_APP", "CLOSE", "CONTROL_AUDIO", "CONTROL_POWER", "CONTROL_INPUT_TV",
    "CONTROL_INPUT_MEDIA_PLAYBACK", "CONTROL_INPUT_TEXT", "CONTROL_MOUSE_AND_KEYBOARD", "CONTROL_INPUT_JOYSTICK",
    "READ_INSTALLED_APPS", "READ_RUNNING_APPS", "READ_INPUT_DEVICE_LIST", "READ_CURRENT_CHANNEL",
    "READ_TV_CHANNEL_LIST", "WRITE_NOTIFICATION_TOAST",
];

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

fn now_secs() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Minimal websocket client (text frames, masked, answers pings).
struct WebSocket {
    r: BufReader<Box<dyn Stream>>,
}

impl WebSocket {
    fn connect(url: &str, timeout: Duration) -> Result<WebSocket, String> {
        let (secure, rest) = if let Some(r) = url.strip_prefix("wss://") {
            (true, r)
        } else if let Some(r) = url.strip_prefix("ws://") {
            (false, r)
        } else {
            return Err(format!("bad address {url}"));
        };
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().map_err(|e| e.to_string())?),
            None => (hostport, if secure { 443 } else { 80 }),
        };
        let addr = (host, port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address")?;
        let tcp = TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
        tcp.set_read_timeout(Some(timeout)).ok();
        tcp.set_write_timeout(Some(timeout)).ok();
        let stream: Box<dyn Stream> = if secure {
            // The TV uses a self-signed certificate, so it cannot be verified.
            let tls = native_tls::TlsConnector::builder()
                .danger_accept_invalid_certs(true)
                .danger_accept_invalid_hostnames(true)
                .build()
                .map_err(|e| e.to_string())?;
            Box::new(tls.connect(host, tcp).map_err(|e| e.to_string())?)
        } else {
            Box::new(tcp)
        };
        let mut r = BufReader::new(stream);
        let key = base64_encode(&(0..16).map(|_| fastrand::u8(..)).collect::<Vec<_>>());
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        r.get_mut().write_all(req.as_bytes()).map_err(|e| e.to_string())?;
        let mut status = String::new();
        r.read_line(&mut status).map_err(|e| e.to_string())?;
        if !status.contains("101") {
            return Err(format!("TV refused the connection: {}", status.trim()));
        }
        loop {
            let mut line = String::new();
            let n = r.read_line(&mut line).map_err(|e| e.to_string())?;
            if n == 0 || line == "\r\n" {
                break;
            }
        }
        Ok(WebSocket { r })
    }

    fn set_timeout(&mut self, _t: Duration) {
        // Timeouts are set on the socket at connect time; pairing simply retries reads.
    }

    fn send_frame(&mut self, data: &[u8], opcode: u8) -> Result<(), String> {
        let mut frame = vec![0x80 | opcode];
        let n = data.len();
        if n < 126 {
            frame.push(0x80 | n as u8);
        } else if n < 65536 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(n as u64).to_be_bytes());
        }
        let mask: [u8; 4] = [fastrand::u8(..), fastrand::u8(..), fastrand::u8(..), fastrand::u8(..)];
        frame.extend_from_slice(&mask);
        frame.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.r.get_mut().write_all(&frame).map_err(|e| e.to_string())
    }

    fn send(&mut self, text: &str) -> Result<(), String> {
        self.send_frame(text.as_bytes(), 1)
    }

    fn read_exact(&mut self, n: usize) -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; n];
        self.r.read_exact(&mut buf).map_err(|e| format!("TV closed the connection ({e})"))?;
        Ok(buf)
    }

    fn recv(&mut self) -> Result<String, String> {
        let mut message = Vec::new();
        loop {
            let h = self.read_exact(2)?;
            let mut n = (h[1] & 0x7f) as usize;
            if n == 126 {
                let b = self.read_exact(2)?;
                n = u16::from_be_bytes([b[0], b[1]]) as usize;
            } else if n == 127 {
                let b = self.read_exact(8)?;
                n = u64::from_be_bytes(b.try_into().unwrap()) as usize;
            }
            let data = self.read_exact(n)?;
            match h[0] & 0x0f {
                8 => return Err("TV closed the connection".into()),
                9 => {
                    self.send_frame(&data, 10)?;
                    continue;
                }
                10 => continue,
                _ => {}
            }
            message.extend_from_slice(&data);
            if h[0] & 0x80 != 0 {
                return String::from_utf8(message).map_err(|e| e.to_string());
            }
        }
    }
}

fn base64_encode(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

fn key_file() -> PathBuf {
    crate::config::lgtv_dir().join("lgtv.json")
}

struct Tv {
    ws: WebSocket,
    count: u64,
}

impl Tv {
    fn connect(ip: &str, log: &dyn Fn(String)) -> Result<Tv, String> {
        if ip.trim().is_empty() {
            return Err("set the TV's address first".into());
        }
        let ws = match WebSocket::connect(&format!("wss://{ip}:3001/"), Duration::from_secs(10)) {
            Ok(ws) => ws,
            Err(_) => WebSocket::connect(&format!("ws://{ip}:3000/"), Duration::from_secs(10))?,
        };
        let mut tv = Tv { ws, count: 0 };
        tv.register(ip, log)?;
        Ok(tv)
    }

    fn register(&mut self, ip: &str, log: &dyn Fn(String)) -> Result<(), String> {
        let keys: Value = std::fs::read_to_string(key_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
        let key = keys.get(ip).and_then(|k| k.as_str()).map(String::from);
        let mut payload = json!({
            "forcePairing": false,
            "pairingType": "PROMPT",
            "manifest": {"manifestVersion": 1, "permissions": PERMISSIONS},
        });
        if let Some(k) = &key {
            payload["client-key"] = json!(k);
        }
        self.ws.send(&json!({"type": "register", "id": "register", "payload": payload}).to_string())?;
        let started = Instant::now();
        loop {
            let reply: Value = match self.ws.recv() {
                Ok(t) => serde_json::from_str(&t).unwrap_or(json!({})),
                Err(e)
                    if started.elapsed() < Duration::from_secs(90)
                        && ["timed out", "WouldBlock", "Resource temporarily", "os error 35", "os error 10060"]
                            .iter()
                            .any(|w| e.contains(w)) =>
                {
                    continue
                }
                Err(e) => return Err(e),
            };
            if reply.get("type").and_then(|t| t.as_str()) == Some("registered") {
                let new_key = reply["payload"]["client-key"].as_str().unwrap_or("").to_string();
                if Some(&new_key) != key.as_ref() && !new_key.is_empty() {
                    let mut keys = keys.clone();
                    keys[ip] = json!(new_key);
                    let _ = std::fs::create_dir_all(crate::config::lgtv_dir());
                    let _ = std::fs::write(key_file(), keys.to_string());
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(key_file(), std::fs::Permissions::from_mode(0o600));
                    }
                }
                return Ok(());
            }
            if reply.get("type").and_then(|t| t.as_str()) == Some("error") {
                return Err(format!("Pairing failed: {}", reply.get("error").and_then(|e| e.as_str()).unwrap_or("")));
            }
            if reply["payload"]["pairingType"].as_str() == Some("PROMPT") {
                log("Accept the connection request on the TV with your remote…".into());
                self.ws.set_timeout(Duration::from_secs(90));
            }
        }
    }

    fn call(&mut self, uri: &str, payload: Value) -> Result<Value, String> {
        self.count += 1;
        let rid = format!("req{}", self.count);
        self.ws.send(&json!({"type": "request", "id": rid, "uri": format!("ssap://{uri}"), "payload": payload}).to_string())?;
        loop {
            let reply: Value = serde_json::from_str(&self.ws.recv()?).unwrap_or(json!({}));
            if reply.get("id").and_then(|i| i.as_str()) != Some(&rid) {
                continue;
            }
            let body = reply.get("payload").cloned().unwrap_or(json!({}));
            if reply.get("type").and_then(|t| t.as_str()) == Some("error") || body.get("returnValue") == Some(&json!(false)) {
                let why = reply.get("error").and_then(|e| e.as_str()).or(body.get("errorText").and_then(|e| e.as_str())).unwrap_or("error");
                return Err(format!("TV error: {why}"));
            }
            return Ok(body);
        }
    }

    fn keys(&mut self, names: &[String]) -> Result<(), String> {
        let path = self.call("com.webos.service.networkinput/getPointerInputSocket", json!({}))?;
        let path = path["socketPath"].as_str().ok_or("no pointer socket")?.to_string();
        let mut pointer = WebSocket::connect(&path, Duration::from_secs(10))?;
        for name in names {
            pointer.send(&format!("type:button\nname:{}\n\n", name.to_uppercase()))?;
            std::thread::sleep(Duration::from_millis(300));
        }
        Ok(())
    }

    fn foreground(&mut self) -> String {
        self.call("com.webos.applicationManager/getForegroundAppInfo", json!({}))
            .ok()
            .and_then(|v| v.get("appId").and_then(|a| a.as_str()).map(String::from))
            .unwrap_or_default()
    }
}

/// Wake-on-LAN: the magic packet to the local broadcast address, three times.
pub fn wake(ip: &str, mac: &str) -> Result<(), String> {
    let hex: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return Err("set the TV's MAC address (aa:bb:cc:dd:ee:ff) first".into());
    }
    let bytes: Vec<u8> = (0..6).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
    let mut packet = vec![0xffu8; 6];
    for _ in 0..16 {
        packet.extend_from_slice(&bytes);
    }
    let s = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    s.set_broadcast(true).map_err(|e| e.to_string())?;
    let broadcast = match ip.rsplit_once('.') {
        Some((net, _)) => format!("{net}.255"),
        None => "255.255.255.255".into(),
    };
    for _ in 0..3 {
        s.send_to(&packet, (broadcast.as_str(), 9)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Shares only adhan.mp3, only with the TV, on this computer's home network address.
fn serve_adhan(ip: &str, data: Arc<Vec<u8>>) -> Result<(String, Arc<Mutex<bool>>), String> {
    let probe = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    probe.connect((ip, 9)).map_err(|e| e.to_string())?;
    let mine = probe.local_addr().map_err(|e| e.to_string())?.ip();
    let listener = TcpListener::bind((mine, 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).ok();
    let stop = Arc::new(Mutex::new(false));
    let stop2 = stop.clone();
    let tv_ip = ip.to_string();
    std::thread::spawn(move || loop {
        if *stop2.lock().unwrap() {
            break;
        }
        match listener.accept() {
            Ok((stream, peer)) => {
                let data = data.clone();
                let allowed = peer.ip().to_string() == tv_ip;
                std::thread::spawn(move || {
                    let _ = answer(stream, &data, allowed);
                });
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    });
    Ok((format!("http://{mine}:{port}/adhan.mp3"), stop))
}

fn answer(stream: TcpStream, data: &[u8], allowed: bool) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut r = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    r.read_line(&mut first)?;
    let mut range: Option<(usize, Option<usize>)> = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("range: bytes=") {
            let v = v.trim();
            if let Some((a, b)) = v.split_once('-') {
                if let Ok(a) = a.parse() {
                    range = Some((a, b.parse().ok()));
                }
            }
        }
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let mut w = stream;
    if !allowed || path != "/adhan.mp3" {
        w.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }
    let last = data.len().saturating_sub(1);
    let (start, end) = match range {
        Some((a, b)) => (a.min(last), b.unwrap_or(last).min(last)),
        None => (0, last),
    };
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: audio/mpeg\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n",
        if range.is_some() { "206 Partial Content" } else { "200 OK" },
        end - start + 1
    );
    if range.is_some() {
        head.push_str(&format!("Content-Range: bytes {start}-{end}/{}\r\n", data.len()));
    }
    head.push_str("\r\n");
    w.write_all(head.as_bytes())?;
    if method != "HEAD" {
        let _ = w.write_all(&data[start..=end]);
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Pair,
    /// Look for LG TVs on the Wi-Fi.
    Find,
    Wake,
    Off,
    VolumeUp,
    VolumeDown,
    SetVolume(i64),
    GetVolume,
    Mute(bool),
    Play,
    Pause,
    Stop,
    Launch(String, String),
    /// Open an app with launch parameters (the TV app reads quran, demo, intro, restUntil).
    LaunchWith(String, Value, String),
    OpenUrl(String),
    YouTube(String),
    Input(String),
    ListInputs,
    Key(String),
    Message(String),
    /// Adhan on the TV now, for this prayer.
    Adhan(String),
}

/// What the person sees in the remote panel.
#[derive(Default)]
pub struct Status {
    pub log: VecDeque<String>,
    pub busy: bool,
    pub volume: Option<i64>,
    pub inputs: Vec<(String, String)>,
    pub paired: bool,
    /// Rest screen requested by the PS5 play limit (ms since 1970).
    pub rest_until: Option<i64>,
    pub played_secs: f64,
    /// LG TVs found on the Wi-Fi by "Find my TV".
    pub found: Vec<String>,
    pub searching: bool,
    /// The TV's MAC address, learnt when pairing (for "Turn on").
    pub mac_found: Option<String>,
}

impl Status {
    fn say(&mut self, line: String) {
        let t = chrono::Local::now().format("%H:%M");
        self.log.push_back(format!("{t}  {line}"));
        while self.log.len() > 40 {
            self.log.pop_front();
        }
    }
}

#[derive(Clone, Default)]
pub struct Settings {
    pub ip: String,
    pub mac: String,
    pub open_home: bool,
    pub play_limit: bool,
    pub play_minutes: u32,
    pub rest_minutes: u32,
    pub adhan_seconds: u32,
}

pub struct Remote {
    tx: Sender<Cmd>,
    pub status: Arc<Mutex<Status>>,
    pub settings: Arc<Mutex<Settings>>,
}

impl Remote {
    pub fn start(settings: Settings, adhan: Arc<Vec<u8>>) -> Remote {
        let (tx, rx) = channel::<Cmd>();
        let status = Arc::new(Mutex::new(Status::default()));
        let settings = Arc::new(Mutex::new(settings));
        {
            let status = status.clone();
            let settings = settings.clone();
            std::thread::spawn(move || worker(rx, status, settings, adhan));
        }
        {
            let status = status.clone();
            let settings = settings.clone();
            std::thread::spawn(move || monitor(status, settings));
        }
        Remote { tx, status, settings }
    }

    pub fn sender(&self) -> Sender<Cmd> {
        self.tx.clone()
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
}

fn worker(rx: Receiver<Cmd>, status: Arc<Mutex<Status>>, settings: Arc<Mutex<Settings>>, adhan: Arc<Vec<u8>>) {
    for cmd in rx {
        let s = settings.lock().unwrap().clone();
        status.lock().unwrap().busy = true;
        let st = status.clone();
        let log = move |line: String| st.lock().unwrap().say(line);
        let result = run(&cmd, &s, &status, &adhan, &log);
        let mut stt = status.lock().unwrap();
        stt.busy = false;
        match result {
            Ok(Some(msg)) => stt.say(msg),
            Ok(None) => {}
            Err(e) => stt.say(format!("Could not reach the TV at {} ({e})", s.ip)),
        }
    }
}

fn run(cmd: &Cmd, s: &Settings, status: &Arc<Mutex<Status>>, adhan: &Arc<Vec<u8>>, log: &dyn Fn(String)) -> Result<Option<String>, String> {
    if let Cmd::Find = cmd {
        status.lock().unwrap().searching = true;
        let found = find_tvs();
        let mut st = status.lock().unwrap();
        st.searching = false;
        st.found = found.clone();
        return Ok(Some(match found.len() {
            0 => "No LG TV found on this Wi-Fi: is it on, and on the same network?".into(),
            1 => format!("Found your TV at {}", found[0]),
            n => format!("Found {n} TVs: pick yours"),
        }));
    }
    if let Cmd::Wake = cmd {
        wake(&s.ip, &s.mac)?;
        return Ok(Some("Wake signal sent.".into()));
    }
    if let Cmd::Adhan(name) = cmd {
        return play_adhan(s, name, adhan, log).map(|_| None);
    }
    let mut tv = Tv::connect(&s.ip, log)?;
    status.lock().unwrap().paired = true;
    let simple = |tv: &mut Tv, uri: &str| tv.call(uri, json!({})).map(|_| ());
    let msg = match cmd {
        Cmd::Pair => {
            // Learn the MAC address for "Turn on" (the TV may not allow it).
            if let Ok(info) = tv.call("com.webos.service.connectionmanager/getinfo", json!({})) {
                let mac = [&info["wiredInfo"]["macAddress"], &info["wifiInfo"]["macAddress"]]
                    .iter()
                    .filter_map(|v| v.as_str())
                    .find(|m| !m.is_empty())
                    .map(String::from);
                status.lock().unwrap().mac_found = mac;
            }
            "Paired with the TV".to_string()
        }
        Cmd::Off => {
            simple(&mut tv, "system/turnOff")?;
            "TV turned off".into()
        }
        Cmd::Play => {
            simple(&mut tv, "media.controls/play")?;
            "Play".into()
        }
        Cmd::Pause => {
            simple(&mut tv, "media.controls/pause")?;
            "Pause".into()
        }
        Cmd::Stop => {
            simple(&mut tv, "media.controls/stop")?;
            "Stop".into()
        }
        Cmd::VolumeUp | Cmd::VolumeDown | Cmd::SetVolume(_) | Cmd::GetVolume | Cmd::Mute(_) => {
            match cmd {
                Cmd::VolumeUp => simple(&mut tv, "audio/volumeUp")?,
                Cmd::VolumeDown => simple(&mut tv, "audio/volumeDown")?,
                Cmd::SetVolume(v) => {
                    tv.call("audio/setVolume", json!({"volume": (*v).clamp(0, 100)}))?;
                }
                Cmd::Mute(m) => {
                    tv.call("audio/setMute", json!({"mute": m}))?;
                }
                _ => {}
            }
            let r = tv.call("audio/getVolume", json!({}))?;
            let st = r.get("volumeStatus").cloned().unwrap_or(r);
            let v = st.get("volume").and_then(|v| v.as_i64());
            status.lock().unwrap().volume = v;
            match (cmd, v) {
                (Cmd::Mute(true), _) => "Muted".into(),
                (Cmd::Mute(false), _) => "Sound on".into(),
                (_, Some(v)) => format!("Volume {v}"),
                _ => "Volume changed".into(),
            }
        }
        Cmd::LaunchWith(id, params, label) => {
            tv.call("system.launcher/launch", json!({"id": id, "params": params}))?;
            format!("Asked {label}")
        }
        Cmd::Launch(id, label) => {
            tv.call("system.launcher/launch", json!({"id": id}))?;
            format!("Opened {label}")
        }
        Cmd::OpenUrl(url) => {
            tv.call("system.launcher/open", json!({"target": url}))?;
            format!("Opened {url}")
        }
        Cmd::YouTube(url) => {
            tv.call("system.launcher/launch", json!({"id": "youtube.leanback.v4", "params": {"contentTarget": url}}))?;
            "Playing on YouTube".into()
        }
        Cmd::Input(id) => {
            tv.call("tv/switchInput", json!({"inputId": id}))?;
            format!("Input {id}")
        }
        Cmd::ListInputs => {
            let r = tv.call("tv/getExternalInputList", json!({}))?;
            let list: Vec<(String, String)> = r["devices"]
                .as_array()
                .map(|d| {
                    d.iter()
                        .map(|x| (x["id"].as_str().unwrap_or("").to_string(), x["label"].as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let n = list.len();
            status.lock().unwrap().inputs = list;
            format!("{n} inputs found")
        }
        Cmd::Key(name) => {
            tv.keys(&[name.clone()])?;
            return Ok(None);
        }
        Cmd::Message(text) => {
            tv.call("system.notifications/createToast", json!({"message": text}))?;
            "Message shown on the TV".into()
        }
        Cmd::Wake | Cmd::Adhan(_) | Cmd::Find => unreachable!(),
    };
    Ok(Some(msg))
}

/// Pause what is on, play the adhan full screen in the TV's browser, then go back.
fn play_adhan(s: &Settings, name: &str, adhan: &Arc<Vec<u8>>, log: &dyn Fn(String)) -> Result<(), String> {
    let mut tv = connect_retry(&s.ip, log)?;
    let before = tv.foreground();
    if before == APP_ID {
        log(format!("{name}: the TV home screen plays the adhan itself"));
        return Ok(()); // the home screen app plays it itself
    }
    let _ = tv.call("media.controls/pause", json!({})); // live TV and HDMI cannot be paused
    let _ = tv.call("system.notifications/createToast", json!({"message": format!("Time for {name}")}));
    if adhan.is_empty() {
        return Err("no adhan recording".into());
    }
    let (url, stop) = serve_adhan(&s.ip, adhan.clone())?;
    let opened = tv.call("system.launcher/open", json!({"target": url}));
    log(format!("Adhan for {name} playing on the TV"));
    if opened.is_ok() {
        std::thread::sleep(Duration::from_secs(s.adhan_seconds.max(10) as u64));
    }
    *stop.lock().unwrap() = true;
    opened?;
    let mut tv = connect_retry(&s.ip, log)?;
    let now = tv.foreground();
    // Only switch back if the adhan player is still showing, not if someone changed app.
    if !before.is_empty() && now.contains("browser") {
        let _ = tv.call("system.launcher/launch", json!({"id": before}));
    }
    Ok(())
}

fn connect_retry(ip: &str, log: &dyn Fn(String)) -> Result<Tv, String> {
    let mut last = String::new();
    for attempt in 0..4 {
        match Tv::connect(ip, log) {
            Ok(tv) => return Ok(tv),
            Err(e) => last = e,
        }
        if attempt < 3 {
            std::thread::sleep(Duration::from_secs(5));
        }
    }
    Err(last)
}

/// PS5 play time since the last full rest, kept in the same file as the `tv` script.
#[derive(Default)]
struct PlayGuard {
    played: f64,
    rest_until: f64,
    last: f64,
    away_since: f64,
    warned: bool,
}

fn play_file() -> PathBuf {
    crate::config::lgtv_dir().join("lgtv-playtime.json")
}

impl PlayGuard {
    fn load(play_minutes: u32) -> PlayGuard {
        let v: Value = std::fs::read_to_string(play_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
        let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let played = f("played");
        PlayGuard {
            played,
            rest_until: f("rest_until"),
            last: f("last"),
            away_since: f("away_since"),
            warned: played >= (play_minutes as f64 - 5.0) * 60.0,
        }
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(crate::config::lgtv_dir());
        let _ = std::fs::write(
            play_file(),
            json!({"played": self.played, "rest_until": self.rest_until, "last": self.last, "away_since": self.away_since}).to_string(),
        );
    }

    /// "warn", "rest" or None for the app now on screen.
    fn tick(&mut self, app: &str, now: f64, play_min: u32, rest_min: u32) -> Option<&'static str> {
        let step = (now - self.last).clamp(0.0, 30.0); // ignore gaps while the computer slept
        self.last = now;
        let mut action = None;
        let play = play_min as f64 * 60.0;
        let rest = rest_min as f64 * 60.0;
        if now < self.rest_until {
            if app == PS5_APP {
                action = Some("rest"); // went back too early
            }
        } else if app == PS5_APP {
            if self.away_since > 0.0 && now - self.away_since >= rest {
                self.played = 0.0;
                self.warned = false;
            }
            self.away_since = 0.0;
            self.played += step;
            if self.played >= play {
                self.played = 0.0;
                self.warned = false;
                self.rest_until = now + rest;
                action = Some("rest");
            } else if !self.warned && self.played >= play - 5.0 * 60.0 {
                self.warned = true;
                action = Some("warn");
            }
        } else if self.away_since == 0.0 {
            self.away_since = now;
        }
        self.save();
        action
    }
}

/// Every 5 seconds: which app is on the TV. Opens the home app when the TV is switched on
/// and applies the PS5 play limit (each only when turned on in the settings).
fn monitor(status: Arc<Mutex<Status>>, settings: Arc<Mutex<Settings>>) {
    let mut was_off = true;
    let mut guard: Option<PlayGuard> = None;
    let quiet = |_: String| {};
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let s = settings.lock().unwrap().clone();
        if !(s.open_home || s.play_limit) || s.ip.is_empty() {
            was_off = true;
            continue;
        }
        let current = Tv::connect(&s.ip, &quiet).map(|mut tv| tv.foreground()).unwrap_or_default();
        if s.open_home && !current.is_empty() && was_off {
            std::thread::sleep(Duration::from_secs(8)); // let webOS finish restoring its last app
            let r = Tv::connect(&s.ip, &quiet).and_then(|mut tv| tv.call("system.launcher/launch", json!({"id": APP_ID, "params": {"intro": true}})));
            status.lock().unwrap().say(match r {
                Ok(_) => "TV switched on: opened TRT Home".into(),
                Err(e) => format!("Could not open TRT Home ({e})"),
            });
        }
        was_off = current.is_empty();
        if s.play_limit {
            let g = guard.get_or_insert_with(|| PlayGuard::load(s.play_minutes));
            let action = g.tick(&current, now_secs(), s.play_minutes, s.rest_minutes);
            let rest_until = g.rest_until;
            status.lock().unwrap().played_secs = g.played;
            if let Some(action) = action {
                let r = Tv::connect(&s.ip, &quiet).and_then(|mut tv| {
                    if action == "warn" {
                        tv.call("system.notifications/createToast", json!({"message": format!("5 minutes left, then {} minutes rest", s.rest_minutes)}))
                    } else {
                        tv.call("system.launcher/launch", json!({"id": APP_ID, "params": {"rest": {"id": rest_until as i64, "seconds": (rest_until - now_secs()).max(0.0).round() as i64}}}))
                    }
                });
                let mut st = status.lock().unwrap();
                if action == "rest" {
                    st.rest_until = Some((rest_until * 1000.0) as i64);
                    st.say("PS5 time is up: showing the rest screen".into());
                } else {
                    st.say(format!("PS5: 5 minutes left, then {} minutes rest", s.rest_minutes));
                }
                if let Err(e) = r {
                    st.say(format!("Could not show the {action} message ({e})"));
                }
            }
        } else {
            guard = None;
        }
    }
}

/// Finds LG webOS TVs on the local network: an SSDP search for the second-screen service (~3 s).
pub fn find_tvs() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return found };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(600)));
    let search = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: urn:lge-com:service:webos-second-screen:1\r\n\r\n";
    let end = Instant::now() + Duration::from_millis(3200);
    let mut sent = 0;
    let mut buf = [0u8; 2048];
    while Instant::now() < end {
        if sent < 3 {
            let _ = sock.send_to(search.as_bytes(), "239.255.255.250:1900");
            sent += 1;
        }
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            let ip = from.ip().to_string();
            if (text.contains("webos") || text.contains("lge")) && !found.contains(&ip) {
                found.push(ip);
            }
        }
    }
    found
}

pub fn reset_playtime() {
    let _ = std::fs::remove_file(play_file());
}

#[cfg(test)]
mod find_tests {
    #[test]
    fn find_answers_within_a_few_seconds() {
        let t = std::time::Instant::now();
        let found = super::find_tvs();
        println!("found {found:?} in {:?}", t.elapsed());
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
    }
}
