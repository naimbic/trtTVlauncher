//! The Mac side of the phone remote: connects out to the person's remote API (server.py, e.g. on
//! a Coolify subdomain), picks up the phone's commands and carries them out on the LG TV. App
//! commands normally go to the TV app itself (trt-remote.js); when it isn't connected the API
//! sends them here and the TV app is opened with the matching launch parameters instead.

use crate::tv::{self, Cmd};
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Default)]
pub struct Settings {
    pub url: String,
    pub token: String,
    pub enabled: bool,
}

pub struct Relay {
    pub settings: Arc<Mutex<Settings>>,
    /// What the Mac reports (prayer times, city), refreshed by the app.
    pub report: Arc<Mutex<Value>>,
    /// "Connected", or why not.
    pub state: Arc<Mutex<String>>,
}

impl Relay {
    pub fn start(settings: Settings, tv: Sender<Cmd>, tv_status: Arc<Mutex<tv::Status>>, tv_settings: Arc<Mutex<tv::Settings>>) -> Relay {
        let settings = Arc::new(Mutex::new(settings));
        let report = Arc::new(Mutex::new(json!({})));
        let state = Arc::new(Mutex::new(String::from("Off")));
        {
            let (settings, report, state) = (settings.clone(), report.clone(), state.clone());
            std::thread::spawn(move || run(settings, report, state, tv, tv_status, tv_settings));
        }
        Relay { settings, report, state }
    }
}

fn base(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

fn run(
    settings: Arc<Mutex<Settings>>,
    report: Arc<Mutex<Value>>,
    state: Arc<Mutex<String>>,
    tv: Sender<Cmd>,
    tv_status: Arc<Mutex<tv::Status>>,
    tv_settings: Arc<Mutex<tv::Settings>>,
) {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(40)).build();
    let mut results: Vec<Value> = Vec::new();
    loop {
        let s = settings.lock().unwrap().clone();
        if !s.enabled || s.url.trim().is_empty() || s.token.trim().is_empty() {
            *state.lock().unwrap() = if s.enabled { "Set the address and key".into() } else { "Off".into() };
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        let url = base(&s.url);
        let auth = format!("Bearer {}", s.token.trim());
        // Report status and the results of the last commands.
        let status = {
            let st = tv_status.lock().unwrap();
            let mut r = report.lock().unwrap().clone();
            r["tv"] = json!({
                "paired": st.paired,
                "volume": st.volume,
                "address_set": !tv_settings.lock().unwrap().ip.is_empty(),
                "last": st.log.back().cloned().unwrap_or_default(),
            });
            r
        };
        let sent = agent
            .post(&format!("{url}/api/agent/report"))
            .set("Authorization", &auth)
            .set("Content-Type", "application/json")
            .send_string(&json!({"agent": "mac", "status": status, "results": results}).to_string());
        match sent {
            Ok(_) => results.clear(),
            Err(ureq::Error::Status(401, _)) => {
                *state.lock().unwrap() = "The key is wrong".into();
                std::thread::sleep(Duration::from_secs(10));
                continue;
            }
            Err(e) => {
                *state.lock().unwrap() = format!("Can't reach the API ({})", short(&e.to_string()));
                std::thread::sleep(Duration::from_secs(10));
                continue;
            }
        }
        // Wait for commands (up to 25 s).
        let polled = agent.get(&format!("{url}/api/agent/poll?agent=mac&wait=25")).set("Authorization", &auth).call();
        let commands: Vec<Value> = match polled.map_err(|e| e.to_string()).and_then(|r| r.into_string().map_err(|e| e.to_string())).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
            Ok(v) => v["commands"].as_array().cloned().unwrap_or_default(),
            Err(e) => {
                *state.lock().unwrap() = format!("Can't reach the API ({})", short(&e));
                std::thread::sleep(Duration::from_secs(10));
                continue;
            }
        };
        *state.lock().unwrap() = "Connected: the phone can reach the TV".into();
        for c in commands {
            let id = c["id"].as_str().unwrap_or("").to_string();
            let cmd = c["cmd"].as_str().unwrap_or("");
            let (ok, message) = carry_out(cmd, &c["arg"], &tv);
            results.push(json!({"id": id, "ok": ok, "message": message}));
        }
    }
}

fn short(e: &str) -> String {
    e.chars().take(60).collect()
}

fn text(arg: &Value, key: &str) -> String {
    arg.get(key).and_then(|v| v.as_str()).or(arg.as_str()).unwrap_or("").trim().to_string()
}

/// One phone command, done on the TV.
fn carry_out(cmd: &str, arg: &Value, tv: &Sender<Cmd>) -> (bool, String) {
    let send = |c: Cmd| tv.send(c).is_ok();
    let home = |params: Value, what: &str| {
        send(Cmd::LaunchWith(tv::APP_ID.into(), params, "TRT Home".into()));
        (true, format!("{what} on the TV (through the Mac)"))
    };
    match cmd {
        "ping" => (true, "The Mac is here".into()),
        "tv.power_on" => (send(Cmd::Wake), "Wake signal sent".into()),
        "tv.power_off" => (send(Cmd::Off), "Turning the TV off".into()),
        "tv.volume_up" => (send(Cmd::VolumeUp), "Volume up".into()),
        "tv.volume_down" => (send(Cmd::VolumeDown), "Volume down".into()),
        "tv.volume_set" => {
            let n = arg.get("n").and_then(|v| v.as_i64()).or(arg.as_i64()).unwrap_or(15).clamp(0, 100);
            (send(Cmd::SetVolume(n)), format!("Volume {n}"))
        }
        "tv.mute" => (send(Cmd::Mute(true)), "Muted".into()),
        "tv.unmute" => (send(Cmd::Mute(false)), "Sound on".into()),
        "tv.play" => (send(Cmd::Play), "Play".into()),
        "tv.pause" => (send(Cmd::Pause), "Pause".into()),
        "tv.stop" => (send(Cmd::Stop), "Stop".into()),
        "tv.key" => {
            let k = text(arg, "name").to_uppercase();
            let allowed = ["UP", "DOWN", "LEFT", "RIGHT", "ENTER", "BACK", "HOME", "MENU", "EXIT"];
            if allowed.contains(&k.as_str()) { (send(Cmd::Key(k.clone())), k) } else { (false, "Unknown key".into()) }
        }
        "tv.home" => (send(Cmd::Launch(tv::APP_ID.into(), "TRT Home".into())), "Opening TRT Home".into()),
        "tv.ps5" => (send(Cmd::Launch(tv::PS5_APP.into(), "PS5".into())), "Switching to the PS5".into()),
        "tv.live" => (send(Cmd::Launch(tv::LIVE_APP.into(), "Live TV".into())), "Switching to Live TV".into()),
        "tv.input" => {
            let id = text(arg, "id");
            if id.is_empty() { (false, "Which input?".into()) } else { (send(Cmd::Input(id.clone())), format!("Input {id}")) }
        }
        "tv.message" => {
            let t = text(arg, "text");
            if t.is_empty() { (false, "Empty message".into()) } else { (send(Cmd::Message(t.chars().take(200).collect())), "Message shown on the TV".into()) }
        }
        "tv.open_url" | "tv.youtube" => {
            let u = text(arg, "url");
            if !(u.starts_with("https://") || u.starts_with("http://")) {
                return (false, "Give a web address".into());
            }
            let c = if cmd == "tv.youtube" || u.contains("youtube.com") || u.contains("youtu.be") { Cmd::YouTube(u) } else { Cmd::OpenUrl(u) };
            (send(c), "Opening it on the TV".into())
        }
        "tv.adhan_test" => (send(Cmd::Adhan("prayer".into())), "Adhan on the TV now".into()),
        // The TV app isn't connected: open it with the launch parameters it understands.
        "app.quran.open" | "app.quran.toggle" => home(json!({"quran": true}), "Quran opening"),
        "app.quran.close" => home(json!({"quran": false}), "Quran closing"),
        "app.adhan.preview" => home(json!({"demo": true}), "Adhan preview"),
        "app.intro" => home(json!({"intro": true}), "Today's aya"),
        "app.quran.surah" => (false, "Choosing a surah needs the TV app connected (trt-remote.js)".into()),
        c if c.starts_with("app.") => (false, "The TV app isn't connected: add trt-remote.js to it for this button".into()),
        _ => (false, "Unknown command".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Needs server.py running on 127.0.0.1:18080 with REMOTE_TOKEN=test-token-1234567890.
    #[test]
    #[ignore]
    fn phone_command_reaches_the_tv_queue() {
        let (tx, rx) = std::sync::mpsc::channel();
        let relay = Relay::start(
            Settings { url: "http://127.0.0.1:18080".into(), token: "test-token-1234567890".into(), enabled: true },
            tx,
            Arc::new(Mutex::new(tv::Status::default())),
            Arc::new(Mutex::new(tv::Settings::default())),
        );
        std::thread::sleep(Duration::from_millis(800));
        let reply = ureq::post("http://127.0.0.1:18080/api/command")
            .set("Authorization", "Bearer test-token-1234567890")
            .send_string(r#"{"cmd":"tv.volume_up"}"#)
            .unwrap()
            .into_string()
            .unwrap();
        println!("phone got: {reply}");
        let got = rx.recv_timeout(Duration::from_secs(5)).expect("a TV command");
        println!("TV queue got: {got:?}; state: {}", relay.state.lock().unwrap());
        assert!(matches!(got, Cmd::VolumeUp));
        let reply = ureq::post("http://127.0.0.1:18080/api/command")
            .set("Authorization", "Bearer test-token-1234567890")
            .send_string(r#"{"cmd":"app.quran.open"}"#)
            .unwrap()
            .into_string()
            .unwrap();
        println!("phone got: {reply}");
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Cmd::LaunchWith(..)));
    }
}
