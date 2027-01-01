//! The two panels that replace the TV's own menus on a computer: settings (the gear) and the
//! LG TV remote (the TV button), drawn with egui's widgets.

use crate::app::{App, L};
use crate::config::Config;
use crate::prayer::{self, CITIES};
use crate::quran::{self, RECITERS};
use crate::tv::{self, Cmd};
use chrono::Timelike;
use egui::{Color32, RichText};

pub struct RemoteFields {
    pub ip: String,
    pub mac: String,
    pub message: String,
    pub url: String,
    pub volume: i64,
}

impl RemoteFields {
    pub fn new(cfg: &Config) -> Self {
        RemoteFields { ip: cfg.tv_ip.clone(), mac: cfg.tv_mac.clone(), message: String::new(), url: String::new(), volume: 15 }
    }
}

fn style(ctx: &egui::Context, u: f32) {
    let size = (u * 1.05).clamp(12.0, 22.0);
    let mut s = (*ctx.style()).clone();
    use egui::{FontId, TextStyle};
    s.text_styles = [
        (TextStyle::Heading, FontId::proportional(size * 1.35)),
        (TextStyle::Body, FontId::proportional(size)),
        (TextStyle::Button, FontId::proportional(size)),
        (TextStyle::Small, FontId::proportional(size * 0.8)),
        (TextStyle::Monospace, FontId::monospace(size * 0.85)),
    ]
    .into();
    s.visuals = egui::Visuals::dark();
    s.visuals.window_fill = Color32::from_rgba_unmultiplied(10, 16, 24, 242);
    s.visuals.panel_fill = s.visuals.window_fill;
    s.visuals.window_corner_radius = egui::CornerRadius::same((u * 1.4).clamp(6.0, 24.0) as u8);
    s.visuals.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_white_alpha(50));
    s.visuals.selection.bg_fill = Color32::from_rgb(0xff, 0xd8, 0x6b);
    s.visuals.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x0b, 0x11, 0x18));
    s.visuals.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(215);
    s.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x0b, 0x11, 0x18));
    s.visuals.widgets.inactive.weak_bg_fill = Color32::from_white_alpha(22);
    s.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    s.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    s.visuals.widgets.active.corner_radius = egui::CornerRadius::same(8);
    s.spacing.item_spacing = egui::vec2(size * 0.5, size * 0.45);
    s.spacing.button_padding = egui::vec2(size * 0.7, size * 0.3);
    s.spacing.window_margin = egui::Margin::same((size * 1.1) as i8);
    ctx.set_style(s);
}

fn gold(text: &str) -> RichText {
    RichText::new(text).color(Color32::from_rgb(0xff, 0xe7, 0xa3)).strong()
}

/// Use this TV address (from "Find my TV" or typed) everywhere.
fn set_tv(app: &mut App, ip: &str) {
    app.cfg.tv_ip = ip.trim().to_string();
    app.remote_fields.ip = app.cfg.tv_ip.clone();
    app.cfg.save();
    app.remote.settings.lock().unwrap().ip = app.cfg.tv_ip.clone();
}

/// "Find my TV", pairing and the TV's state: at the top of Settings and in the TV remote.
fn tv_connect(app: &mut App, ui: &mut egui::Ui) {
    let (found, searching, busy, paired, last) = {
        let st = app.remote.status.lock().unwrap();
        (st.found.clone(), st.searching, st.busy, st.paired, st.log.back().cloned().unwrap_or_default())
    };
    let state = if app.cfg.tv_ip.is_empty() {
        "Not connected yet: your Mac and TV must be on the same Wi-Fi.".to_string()
    } else if paired {
        format!("TV at {} · paired", app.cfg.tv_ip)
    } else {
        format!("TV at {} · press Pair and accept on the TV", app.cfg.tv_ip)
    };
    ui.label(RichText::new(state).color(Color32::from_rgb(0x9f, 0xd8, 0xff)));
    ui.horizontal_wrapped(|ui| {
        let find = egui::Button::new(RichText::new("Find my TV").strong().color(Color32::from_rgb(0x0b, 0x15, 0x30)))
            .fill(Color32::from_rgb(0xff, 0xd8, 0x6b));
        if ui.add_enabled(!searching, find).clicked() {
            app.remote.send(Cmd::Find);
        }
        if ui.add_enabled(!app.cfg.tv_ip.is_empty(), egui::Button::new("Pair")).on_hover_text("Accept the request that appears on the TV").clicked() {
            app.remote.send(Cmd::Pair);
        }
        if !app.remote_open && ui.button("Open TV remote").clicked() {
            app.remote_open = true;
        }
        if searching || busy {
            ui.spinner();
            if searching {
                ui.label("Looking on your Wi-Fi…");
            }
        }
    });
    if !found.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for ip in &found {
                let chosen = *ip == app.cfg.tv_ip;
                if ui.selectable_label(chosen, format!("TV at {ip}")).clicked() && !chosen {
                    set_tv(app, ip);
                    app.remote.send(Cmd::Pair);
                }
            }
        });
    }
    if !last.is_empty() {
        ui.label(RichText::new(last).small().weak());
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    // What "Find my TV" and pairing learnt: one TV found fills in the address and pairs;
    // the MAC address fills in for "Turn on".
    let (one, mac) = {
        let mut st = app.remote.status.lock().unwrap();
        let one = if st.found.len() == 1 && st.found[0] != app.cfg.tv_ip { Some(st.found[0].clone()) } else { None };
        (one, st.mac_found.take())
    };
    if let Some(ip) = one {
        set_tv(app, &ip);
        app.remote.send(Cmd::Pair);
    }
    if let Some(m) = mac {
        if app.cfg.tv_mac.trim().is_empty() {
            app.cfg.tv_mac = m.clone();
            app.remote_fields.mac = m.clone();
            app.cfg.save();
            app.remote.settings.lock().unwrap().mac = m;
        }
    }
    let win = ctx.screen_rect();
    let l = L::new(win);
    style(ctx, l.u);
    if app.settings_open {
        settings(app, ctx, &l);
    }
    if app.remote_open {
        remote(app, ctx, &l);
    }
}

fn settings(app: &mut App, ctx: &egui::Context, l: &L) {
    let mut open = true;
    egui::Window::new(gold("Settings"))
        .id(egui::Id::new("settings-window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_pos(egui::pos2(l.right(4.0) - l.v(30.0), l.top(7.0)))
        .default_width(l.v(26.0))
        .show(ctx, |ui| {
            ui.label(gold("Your LG TV"));
            tv_connect(app, ui);
            ui.separator();
            ui.label(gold("City (prayer times and weather)"));
            ui.horizontal_wrapped(|ui| {
                for (n, c) in CITIES.iter().enumerate() {
                    if ui.selectable_label(app.cfg.city == n, c.0).clicked() && app.cfg.city != n {
                        app.set_city(n);
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(gold("Today's prayer times"));
            let (_, lat, lng) = app.city();
            let times = prayer::prayer_times(app.now.date_naive(), lat, lng);
            egui::Grid::new("times").num_columns(5).spacing([l.v(1.2), 4.0]).show(ui, |ui| {
                for i in 0..5 {
                    ui.label(RichText::new(prayer::name(i, app.now.date_naive())).color(Color32::from_rgb(0x9f, 0xd8, 0xff)));
                }
                ui.end_row();
                for t in times {
                    ui.label(format!("{:02}:{:02}", t.hour(), t.minute()));
                }
                ui.end_row();
            });
            ui.horizontal(|ui| {
                ui.label("Jumu'ah at your mosque");
                let r = ui.add(egui::TextEdit::singleline(&mut app.cfg.jumuah_time).hint_text("13:30").desired_width(l.v(5.0)));
                if r.changed() {
                    prayer::set_jumuah(&app.cfg.jumuah_time);
                    app.cfg.save();
                }
            });
            ui.label(RichText::new("Official times from Morocco's Ministry of Habous when published; calculated otherwise.").small().weak());
            ui.separator();
            ui.label(gold("Quran reciter"));
            let mut who = app.quran.reciter;
            egui::ComboBox::from_id_salt("reciter").selected_text(RECITERS[who].en).show_ui(ui, |ui| {
                for (n, r) in RECITERS.iter().enumerate() {
                    ui.selectable_value(&mut who, n, r.en);
                }
            });
            if who != app.quran.reciter {
                quran::set_reciter(app, who);
            }
            ui.separator();
            let mut changed = false;
            changed |= ui.checkbox(&mut app.cfg.adhan_here, "Play the adhan on this computer").changed();
            changed |= ui.checkbox(&mut app.cfg.buddy, "Little friend who tries to play the Quran (for kids)").changed();
            changed |= ui.checkbox(&mut app.cfg.intro, "Show today's aya or dua when the app opens").changed();
            ui.horizontal(|ui| {
                ui.label("Start reading the Quran after");
                changed |= ui.add(egui::DragValue::new(&mut app.cfg.idle_minutes).range(0..=240).suffix(" min")).changed();
            });
            ui.label(RichText::new("idle (0 = never)").weak());
            if ui.checkbox(&mut app.cfg.fullscreen, "Full screen (F11)").changed() {
                changed = true;
            }
            if changed {
                app.cfg.save();
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui.button("Preview the adhan").clicked() {
                    let (_, lat, lng) = app.city();
                    let (next, _, _) = prayer::next_prayer(app.now, lat, lng);
                    app.settings_open = false;
                    app.celebrate(next, true);
                }
                if ui.button("Today's aya or dua").clicked() {
                    app.settings_open = false;
                    app.show_intro();
                }
                if ui.button("Call the little friend").clicked() {
                    app.settings_open = false;
                    let h = ctx.screen_rect().height() / crate::app::L::new(ctx.screen_rect()).u;
                    let now = app.time;
                    app.buddy.call(now, h);
                }
                if ui.button("Events countdown").clicked() {
                    let open = !app.cfg.events_open;
                    app.set_events(open);
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Prayer times and Hijri dates are estimates; check your local authority. Keys: Esc closes, Space plays or pauses the Quran, F11 full screen.")
                    .small()
                    .weak(),
            );
        });
    if !open {
        app.settings_open = false;
    }
}

fn remote(app: &mut App, ctx: &egui::Context, l: &L) {
    let mut open = true;
    let status = app.remote.status.clone();
    let mut sync = false;
    egui::Window::new(gold("LG TV remote"))
        .id(egui::Id::new("remote-window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_pos(egui::pos2(l.right(4.0) - l.v(34.0), l.top(7.0)))
        .default_width(l.v(30.0))
        .show(ctx, |ui| {
            let busy = status.lock().unwrap().busy;
            tv_connect(app, ui);
            ui.horizontal(|ui| {
                ui.label("TV address");
                let r1 = ui.add(egui::TextEdit::singleline(&mut app.remote_fields.ip).hint_text("192.168.1.50").desired_width(l.v(9.0)));
                ui.label("MAC");
                let r2 = ui.add(egui::TextEdit::singleline(&mut app.remote_fields.mac).hint_text("aa:bb:cc:dd:ee:ff").desired_width(l.v(10.0)));
                if r1.changed() || r2.changed() {
                    app.cfg.tv_ip = app.remote_fields.ip.trim().to_string();
                    app.cfg.tv_mac = app.remote_fields.mac.trim().to_string();
                    app.cfg.save();
                    sync = true;
                }
            });
            let send = |cmd: Cmd| app.remote.send(cmd);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Pair").on_hover_text("Connect for the first time: accept the prompt on the TV").clicked() {
                    send(Cmd::Pair);
                }
                if ui.button("Turn on").clicked() {
                    send(Cmd::Wake);
                }
                if ui.button("Turn off").clicked() {
                    send(Cmd::Off);
                }
                if busy {
                    ui.spinner();
                }
            });
            ui.separator();
            ui.label(gold("Sound"));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Vol −").clicked() {
                    send(Cmd::VolumeDown);
                }
                if ui.button("Vol +").clicked() {
                    send(Cmd::VolumeUp);
                }
                if ui.button("Mute").clicked() {
                    send(Cmd::Mute(true));
                }
                if ui.button("Unmute").clicked() {
                    send(Cmd::Mute(false));
                }
                if let Some(v) = status.lock().unwrap().volume {
                    ui.label(format!("volume {v}"));
                }
            });
            ui.horizontal(|ui| {
                let r = ui.add(egui::Slider::new(&mut app.remote_fields.volume, 0..=100).text("set"));
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    send(Cmd::SetVolume(app.remote_fields.volume));
                }
            });
            ui.separator();
            ui.label(gold("Play and open"));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Play").clicked() {
                    send(Cmd::Play);
                }
                if ui.button("Pause").clicked() {
                    send(Cmd::Pause);
                }
                if ui.button("Stop").clicked() {
                    send(Cmd::Stop);
                }
                if ui.button("PS5 (HDMI 1)").clicked() {
                    send(Cmd::Launch(tv::PS5_APP.into(), "PS5".into()));
                }
                if ui.button("Live TV").clicked() {
                    send(Cmd::Launch(tv::LIVE_APP.into(), "Live TV".into()));
                }
                if ui.button("TRT Home").clicked() {
                    send(Cmd::Launch(tv::APP_ID.into(), "TRT Home".into()));
                }
                if ui.button("Inputs…").clicked() {
                    send(Cmd::ListInputs);
                }
            });
            let inputs = status.lock().unwrap().inputs.clone();
            if !inputs.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (id, label) in inputs {
                        let text = if label.is_empty() { id.clone() } else { format!("{label} ({id})") };
                        if ui.button(text).clicked() {
                            send(Cmd::Input(id));
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut app.remote_fields.url).hint_text("web page or YouTube link").desired_width(l.v(18.0)));
                if ui.button("Open on TV").clicked() && !app.remote_fields.url.trim().is_empty() {
                    let url = app.remote_fields.url.trim().to_string();
                    if url.contains("youtube.com") || url.contains("youtu.be") {
                        send(Cmd::YouTube(url));
                    } else {
                        send(Cmd::OpenUrl(url));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut app.remote_fields.message).hint_text("message to show on the TV").desired_width(l.v(18.0)));
                if ui.button("Show").clicked() && !app.remote_fields.message.trim().is_empty() {
                    send(Cmd::Message(app.remote_fields.message.trim().to_string()));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (label, key) in [("Left", "LEFT"), ("Up", "UP"), ("Down", "DOWN"), ("Right", "RIGHT"), ("OK", "ENTER"), ("Back", "BACK"), ("Home", "HOME")] {
                    if ui.button(label).clicked() {
                        send(Cmd::Key(key.into()));
                    }
                }
            });
            ui.separator();
            ui.label(gold("Phone remote (through your API)"));
            let mut relay_changed = false;
            ui.horizontal(|ui| {
                ui.label("API address");
                relay_changed |= ui.add(egui::TextEdit::singleline(&mut app.cfg.relay_url).hint_text("https://remote.example.com").desired_width(l.v(16.0))).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Key");
                relay_changed |= ui.add(egui::TextEdit::singleline(&mut app.cfg.relay_token).password(true).desired_width(l.v(16.0))).changed();
            });
            relay_changed |= ui.checkbox(&mut app.cfg.relay_enabled, "Let the phone app reach the TV through this Mac").changed();
            ui.label(RichText::new(app.relay.state.lock().unwrap().clone()).small().weak());
            if relay_changed {
                app.cfg.save();
                let mut rs = app.relay.settings.lock().unwrap();
                rs.url = app.cfg.relay_url.clone();
                rs.token = app.cfg.relay_token.clone();
                rs.enabled = app.cfg.relay_enabled;
            }
            ui.separator();
            ui.label(gold("While this app is open"));
            let mut changed = false;
            changed |= ui.checkbox(&mut app.cfg.tv_adhan, "Play the adhan on the TV at prayer times").changed();
            ui.horizontal(|ui| {
                ui.label("   adhan length");
                changed |= ui.add(egui::DragValue::new(&mut app.cfg.adhan_seconds).range(10..=900).suffix(" s")).changed();
                if ui.button("Test now").clicked() {
                    send(Cmd::Adhan("prayer".into()));
                }
            });
            changed |= ui.checkbox(&mut app.cfg.tv_open_home, "Open TRT Home when the TV turns on").changed();
            changed |= ui.checkbox(&mut app.cfg.tv_play_limit, "PS5 time limit").changed();
            ui.horizontal(|ui| {
                ui.label("   play");
                changed |= ui.add(egui::DragValue::new(&mut app.cfg.play_minutes).range(10..=600).suffix(" min")).changed();
                ui.label("then rest");
                changed |= ui.add(egui::DragValue::new(&mut app.cfg.rest_minutes).range(1..=120).suffix(" min")).changed();
            });
            ui.horizontal(|ui| {
                let played = status.lock().unwrap().played_secs;
                ui.label(RichText::new(format!("   PS5: {:.0} of {} min", played / 60.0, app.cfg.play_minutes)).weak());
                if ui.small_button("Reset").clicked() {
                    tv::reset_playtime();
                    status.lock().unwrap().played_secs = 0.0;
                }
            });
            if changed {
                app.cfg.save();
                sync = true;
            }
            ui.separator();
            egui::ScrollArea::vertical().max_height(l.v(8.0)).stick_to_bottom(true).show(ui, |ui| {
                let log = status.lock().unwrap().log.clone();
                if log.is_empty() {
                    ui.label(RichText::new("Set the TV's address, press Pair and accept on the TV. A TV paired with the tv script is already known.").weak());
                }
                for line in log {
                    ui.label(RichText::new(line).small());
                }
            });
        });
    if sync {
        let mut s = app.remote.settings.lock().unwrap();
        s.ip = app.cfg.tv_ip.clone();
        s.mac = app.cfg.tv_mac.clone();
        s.open_home = app.cfg.tv_open_home;
        s.play_limit = app.cfg.tv_play_limit;
        s.play_minutes = app.cfg.play_minutes;
        s.rest_minutes = app.cfg.rest_minutes;
        s.adhan_seconds = app.cfg.adhan_seconds;
    }
    if !open {
        app.remote_open = false;
    }
}
