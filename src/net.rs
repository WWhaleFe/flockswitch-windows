//! Windows input adapter and network service lifetime.
use std::sync::atomic::{AtomicBool, Ordering};
use crate::{
    config::{Config, Edge},
    shared::Shared,
};
use flock_net::{keymap, InputEvent, MouseButton, NetConfig, Os, Platform, Rect, Role, Service, Side};
use flockswitch::key_rules::{echoed, Outbox, Rules};
use flockswitch::held_keys::{release_plan, KeyStep};
use flockswitch::idle::{CONFIG_POLL, NETWORK_POLL, WORKER_STACK};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, POINT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        StationsAndDesktops::{CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_READOBJECTS, UOI_NAME},
        Threading::GetCurrentThreadId,
    },
    UI::{Input::{Ime::{ImmGetDefaultIMEWnd, IME_CMODE_HANGUL}, KeyboardAndMouse::*}, WindowsAndMessaging::*},
};

/// Where files received from another computer are saved.
pub fn received_dir() -> Option<PathBuf> {
    Some(dirs::download_dir()?.join("flockswitch"))
}

/// Choose a local folder with the standard Windows dialog on the UI thread.
#[cfg(windows)]
pub fn pick_folder(start: Option<&std::path::Path>, title: &str) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::{OsStrExt, OsStringExt}};
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{HWND, RPC_E_CHANGED_MODE},
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            UI::Shell::{
                FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
                FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
            },
        },
    };

    // Every successful initialization, including S_FALSE, needs a matching release.
    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 { unsafe { CoUninitialize() }; }
        }
    }

    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if initialized.is_err() && initialized != RPC_E_CHANGED_MODE { return None; }
        let _com = ComGuard(initialized.is_ok());
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST).ok()?;
        let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        dialog.SetTitle(PCWSTR(title.as_ptr())).ok()?;
        if let Some(start) = start.filter(|path| path.is_dir()) {
            let path: Vec<u16> = start.as_os_str().encode_wide().chain(Some(0)).collect();
            // A start folder that cannot be set only changes where the dialog opens.
            let folder: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None);
            if let Ok(folder) = folder {
                let _ = dialog.SetFolder(&folder);
            }
        }
        let owner = HWND(GetForegroundWindow());
        // Cancellation and other dialog errors leave the current setting unchanged.
        dialog.Show(Some(owner)).ok()?;
        let item = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = PathBuf::from(OsString::from_wide(name.as_wide()));
        CoTaskMemFree(Some(name.0.cast()));
        Some(path)
    }
}

// Host tests do not open native Windows dialogs.
#[cfg(not(windows))]
pub fn pick_folder(_start: Option<&std::path::Path>, _title: &str) -> Option<PathBuf> {
    None
}

pub fn config_dir() -> PathBuf {
    Config::base_dir()
}

/// Where the settings window leaves key rules edited on a sub. The window is another
/// process and cannot call the service; the network thread sends them to the master.
fn key_rules_request_path() -> PathBuf {
    Config::path().with_file_name("key-rules.request")
}

/// Asks the running app to send `keys` to the master (a sub's edit of "OS 전환 시").
pub fn request_key_rules(keys: &Rules) -> anyhow::Result<()> {
    Outbox::new(key_rules_request_path()).publish(keys)
}

/// Drops edits waiting for the master (settings reset).
pub fn clear_key_rules() {
    Outbox::new(key_rules_request_path()).clear();
}

/// The running service and the config it runs with, for the edge watcher.
struct Live {
    service: Arc<Service>,
    config: NetConfig,
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn side_of(edge: Edge) -> Side {
    match edge {
        Edge::Left => Side::Left,
        Edge::Right => Side::Right,
        Edge::Top => Side::Top,
        Edge::Bottom => Side::Bottom,
    }
}

fn displays() -> Vec<Rect> {
    crate::edge::platform::displays()
        .into_iter()
        .map(|r| Rect::new(r.x, r.y, r.w, r.h))
        .collect()
}

/// Whether the cursor can cross over `edge` now: this computer is in control and a
/// connected, paired computer sits on that side.
pub fn network_side_ready(edge: Edge) -> bool {
    let live = LIVE.lock().unwrap();
    let Some(live) = live.as_ref() else { return false };
    let side = side_of(edge);
    let status = live.service.status();
    // The computer in the neighbouring cell of the layout (a master's sub or, on a sub,
    // another sub), as long as its link is up.
    let next = flock_net::layout::neighbour_on_side(&status.layout, &status.me.id, side);
    status.running
        && status.me.can_send
        && status.state.mode == "local"
        && next.is_some_and(|id| status.peers.iter().any(|s| s.id == id && s.connected))
}

/// Moves control to the computer on `edge`, entering at the spot matching (x, y).
pub fn cross(edge: Edge, x: f64, y: f64) {
    let live = LIVE.lock().unwrap();
    let Some(live) = live.as_ref() else { return };
    let side = side_of(edge);
    let pos = flock_net::geometry::edge_ratio(&displays(), side, x, y);
    let _ = live.service.cross(side, pos);
}

/// The effect settings a master hands to its subs: the countdown look and the cursor
/// highlight.
const OWN_EDGE_KEYS: [&str; 5] = ["left", "right", "top", "bottom", "on"];
fn app_settings(config: &Config) -> Value {
    let mut edges = serde_json::to_value(&config.edges).unwrap_or_default();
    if let Some(map) = edges.as_object_mut() {
        for key in OWN_EDGE_KEYS {
            map.remove(key);
        }
    }
    json!({ "edges": edges, "haptics": config.haptics, "locate": config.locate,
        "enabled": config.enabled, "trigger_device": config.trigger_device, "follow": config.follow,
        "keep_wheel_mode": config.keep_wheel_mode, "buttons": config.buttons, "hotkeys": config.hotkeys })
}

/// Puts the master's effect settings over a sub's own, keeping its channels and `edges.on`.
fn apply_app_settings(config: &mut Config, app: &Value) {
    macro_rules! read { ($($field:ident),*) => { $(
        if let Some(value) = app.get(stringify!($field)).and_then(|v| serde_json::from_value(v.clone()).ok()) { config.$field = value; }
    )* }; }
    read!(enabled, trigger_device, follow, keep_wheel_mode, buttons, hotkeys);
    if let Some(Value::Object(master)) = app.get("edges") {
        let mut edges = serde_json::to_value(&config.edges).unwrap_or_default();
        if let Some(map) = edges.as_object_mut() {
            for (key, value) in master {
                if !OWN_EDGE_KEYS.contains(&key.as_str()) {
                    map.insert(key.clone(), value.clone());
                }
            }
        }
        if let Ok(edges) = serde_json::from_value(edges) {
            config.edges = edges;
        }
    }
    if let Some(haptics) = app.get("haptics").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        config.haptics = haptics;
    }
    if let Some(locate) = app.get("locate").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        config.locate = locate;
    }
}

/// What this computer is doing on the network, for the header and the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetState {
    Off,
    Idle,
    /// Controlling the computer of this name.
    Controlling(String),
    /// Being controlled by the computer of this name.
    Controlled(String),
}

impl NetState {
    /// From the settings and the service's status (None: no status yet).
    pub fn of(config: &Config, status: Option<&flock_net::Status>) -> NetState {
        let Some(status) = status.filter(|s| s.running && config.network.on && config.network.notice_accepted) else {
            return NetState::Off;
        };
        let name = || {
            let id = status.state.peer.as_deref().unwrap_or_default();
            flockswitch::peers::peer_name(&config.network, Some(status), id).unwrap_or_else(|| id.to_string())
        };
        match status.state.mode.as_str() {
            "controlling" => NetState::Controlling(name()),
            "controlled" => NetState::Controlled(name()),
            _ => NetState::Idle,
        }
    }
}

impl NetState {
    /// The line the header and the tray menu show.
    pub fn text(&self, t: &crate::i18n::Texts) -> String {
        match self {
            NetState::Off => t.net_state_off.to_string(),
            NetState::Idle => t.net_state_idle.to_string(),
            NetState::Controlling(name) => format!("{}{name}{}", t.net_state_controlling_pre, t.net_state_controlling_post),
            NetState::Controlled(name) => format!("{}{name}{}", t.net_state_controlled_pre, t.net_state_controlled_post),
        }
    }
}

/// The running service's status, for the tray menu (which lives in the same process).
pub fn live_status() -> Option<flock_net::Status> {
    LIVE.lock().unwrap().as_ref().map(|live| live.service.status())
}

/// The network config the service runs with: sharing only after consent, the master's
/// effect settings attached, and the app driving the edges when there is a wait.
fn runtime_config(shared: &Shared) -> NetConfig {
    let full = shared.config();
    let mut config = full.network.clone();
    config.config_dir = config_dir();
    config.policy = crate::share_policy::read();
    config.on &= config.notice_accepted;
    config.app_drives_edges = full.edges.on || config.cross_delay_ms > 0;
    if config.role == Role::Master {
        config.app_settings = app_settings(&full);
    }
    config
}

pub fn spawn(shared: Arc<Shared>) -> JoinHandle<()> {
    thread::Builder::new()
        .name("network".into())
        .spawn(move || {
            restore_cursors();
            let mut platform: Option<Arc<WindowsPlatform>> = None;
            let mut service: Option<Arc<Service>> = None;
            let mut mode = String::from("local");
            let mut previous: Option<NetConfig> = None;
            let mut retry = Instant::now() - Duration::from_secs(5);
            let outbox = Arc::new(Mutex::new(Outbox::new(key_rules_request_path())));
            let mut sent_keys: Option<(Rules, Instant)> = None;
            let mut cached: Option<(u64, NetConfig, bool)> = None;
            let mut policy_read = Instant::now();
            while !shared.stopped() {
                let observed = shared.control_changed.revision();
                if shared.stopped() { break; }
                shared.reload_if_edited();
                let version = shared.version();
                if cached.as_ref().is_none_or(|(v, _, _)| *v != version) || policy_read.elapsed() >= Duration::from_secs(1) {
                    policy_read = Instant::now();
                    cached = Some((version, runtime_config(&shared), shared.config().network_edges_allowed()));
                }
                let (_, config, edges_allowed) = cached.as_ref().unwrap();
                if let Some(p) = &platform {
                    p.edges_allowed.store(*edges_allowed, Ordering::Release);
                }
                if !config.on {
                    LIVE.lock().unwrap().take();
                    mode = "local".into();
                    if let Some(s) = service.take() {
                        s.stop();
                    }
                    // Dropping the adapter joins the hook thread and unregisters wake notices.
                    platform.take();
                } else {
                    if service.is_none() && retry.elapsed() >= Duration::from_secs(5) {
                        retry = Instant::now();
                        let input = match WindowsPlatform::new() {
                            Ok(p) => Arc::new(p),
                            Err(e) => {
                                log::error!("initialize network input: {e:#}");
                                shared.control_changed.wait(observed, Some(CONFIG_POLL));
                                continue;
                            }
                        };
                        input.edges_allowed.store(*edges_allowed, Ordering::Release);
                        let paired = shared.clone();
                        let unpaired = shared.clone();
                        let changed = shared.clone();
                        let master = shared.clone();
                        let edited = shared.clone();
                        let master_outbox = outbox.clone();
                        let unpair_outbox = outbox.clone();
                        // No Logitech channels here: `switch_logitech` stays the no-op default.
                        let hooks = flock_net::Hooks {
                            on_paired: Box::new(move |peer| {
                                if let Err(e) = paired.update_config(|c| {
                                    c.network.peers.retain(|p| p.id != peer.id);
                                    c.network.peers.push(peer);
                                }) {
                                    log::error!("save paired computer: {e:#}");
                                }
                            }),
                            on_unpaired: Box::new(move |id| {
                                if let Err(e) = unpaired
                                    .update_config(|c| {
                                        c.network.peers.retain(|p| p.id != id);
                                        c.network.layout.retain(|cell| cell.id != id);
                                    })
                                {
                                    log::error!("save unpaired computer: {e:#}");
                                }
                                // The edits were for that master (or are moot without one).
                                if flockswitch::key_rules::undeliverable(&unpaired.config().network, None) {
                                    unpair_outbox.lock().unwrap().clear();
                                }
                            }),
                            on_peer_changed: Box::new(move |peer| {
                                if let Err(e) = changed.update_config(|c| {
                                    match c.network.peers.iter_mut().find(|p| p.id == peer.id) {
                                        Some(slot) => *slot = peer,
                                        None => c.network.peers.push(peer),
                                    }
                                }) {
                                    log::error!("save computer: {e:#}");
                                }
                            }),
                            on_master_settings: Box::new(move |settings| {
                                // An old master snapshot must not overwrite an offline
                                // edit that has yet to be acknowledged.
                                let outbox = master_outbox.lock().unwrap();
                                let pending = match outbox.latest() {
                                    Ok(keys) => keys,
                                    Err(e) => {
                                        log::warn!("read pending key rules: {e:#}");
                                        return;
                                    }
                                };
                                if let Err(e) = master.update_config(|c| {
                                    settings.apply_to(&mut c.network);
                                    if let Some(keys) = pending { c.network.keys.extend(keys); }
                                    apply_app_settings(c, &settings.app);
                                }) {
                                    log::error!("save master settings: {e:#}");
                                }
                            }),
                            persist_key_rules: Box::new(move |keys| {
                                edited.update_config(|c| c.network.keys = keys.clone())
                            }),
                            open_key_check: Box::new(crate::tray::open_key_check_window),
                            ..flock_net::Hooks::default()
                        };
                        match Service::start(config.clone(), input.clone(), hooks) {
                            Ok(s) => {
                                let s = Arc::new(s);
                                *LIVE.lock().unwrap() =
                                    Some(Live { service: s.clone(), config: config.clone() });
                                service = Some(s);
                                platform = Some(input);
                            }
                            Err(e) => {
                                log::error!("start network: {e:#}");
                                let status = flock_net::Status {
                                    running: false,
                                    me: flock_net::MeStatus {
                                        id: String::new(),
                                        name: config.name.clone(),
                                        port: config.port,
                                        error: Some(format!("{e:#}")),
                                        can_send: true,
                                        displays: vec![],
                                    },
                                    discovered: vec![],
                                    peers: vec![],
                                    state: flock_net::StateStatus {
                                        mode: "local".into(),
                                        peer: None,
                                    },
                                    pairing: None,
                                    transfer: None,
                                    following: None,
                                    layout: vec![],
                                    reconnecting: false,
                                    keys: Default::default(), key_check: None,
                                };
                                let _ = flock_net::write_status(config_dir(), &status);
                            }
                        }
                    } else if previous.as_ref() != Some(config) {
                        if let Some(s) = &service {
                            let _ = s.update_config(config.clone());
                            if let Some(live) = LIVE.lock().unwrap().as_mut() {
                                live.config = config.clone();
                            }
                        }
                    }
                }
                // A service command only queues a send. Keep retrying across service
                // restarts and disconnected links until master settings echo the edit.
                let live_status = service.as_ref().map(|s| s.status());
                if flockswitch::key_rules::undeliverable(config, live_status.as_ref()) {
                    // Unpaired, role changed, reset, or a 2.0 master that ignores edits.
                    outbox.lock().unwrap().clear();
                    sent_keys = None;
                } else if config.on {
                    if let (Some(s), Some(status)) = (&service, &live_status) {
                        let connected = config.peers.iter().any(|p| p.role == Role::Master
                            && status.peers.iter().any(|live| live.id == p.id && live.connected));
                        if connected {
                            let outbox = outbox.lock().unwrap();
                            match outbox.pending() {
                                Ok(Some(keys)) => {
                                    if status.following.is_some() && echoed(&keys, &status.keys) {
                                        if let Err(e) = outbox.confirm(&status.keys) {
                                            log::warn!("confirm key rules from the master: {e:#}");
                                        }
                                        sent_keys = None;
                                    } else if status.following.is_some() && sent_keys.as_ref().is_none_or(|(sent, at)| *sent != keys || at.elapsed() >= Duration::from_secs(1)) {
                                        match s.send_key_rules(keys.clone()) {
                                            Ok(()) => sent_keys = Some((keys, Instant::now())),
                                            Err(e) => log::warn!("send key rules to the master: {e:#}"),
                                        }
                                    }
                                }
                                Ok(None) => sent_keys = None,
                                Err(e) => log::warn!("read pending key rules: {e:#}"),
                            }
                        }
                    }
                }
                if previous.as_ref() != Some(config) {
                    previous = Some(config.clone());
                }
                let running = service.is_some();
                for _ in 0..if running { 5 } else { 1 } {
                    let observed = shared.control_changed.revision();
                    if shared.stopped() || shared.version() != version {
                        break;
                    }
                    shared.control_changed.wait(observed, Some(if running { NETWORK_POLL } else { CONFIG_POLL }));
                    // Woke from sleep or unlocked: look for the other computers again now.
                    if crate::wake::take() {
                        if let Some(s) = &service {
                            log::info!("wake or unlock: reconnecting");
                            let _ = s.reconnect();
                        }
                    }
                    if let Some(s) = &service {
                        let now = s.status().state.mode;
                        // The cursor arrived here, or came back here.
                        let arrived = (mode == "local" && now == "controlled")
                            || (mode == "controlling" && now == "local");
                        if arrived {
                            let locate = shared.config().locate;
                            if locate.on && locate.on_arrival {
                                crate::overlay::locate(&locate);
                            }
                        }
                        mode = now;
                    }
                }
            }
            LIVE.lock().unwrap().take();
            if let Some(s) = service {
                s.stop();
            }
            if let Some(platform) = platform {
                platform.stop_capture();
            }
        })
        .expect("spawning network service")
}

/// A captured move: where the mouse went from where the cursor is. One move larger than
/// any mouse reports (a jump of the cursor itself) is cut down rather than sent whole.
fn motion_from(x: i32, y: i32, from_x: i32, from_y: i32) -> (f64, f64) {
    const MOST: f64 = 400.0;
    (f64::from(x - from_x).clamp(-MOST, MOST), f64::from(y - from_y).clamp(-MOST, MOST))
}

struct Capture {
    sink: Sender<InputEvent>,
    park: (i32, i32),
}
thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}
const OWN_INPUT: usize = 0x464C_4F43;

fn passes_mouse(injected: bool, extra: usize, message: u32) -> bool {
    injected && (extra == OWN_INPUT || message == WM_MOUSEMOVE)
}

fn passes_key(injected: bool, extra: usize) -> bool {
    injected && extra == OWN_INPUT
}

fn browser_nav_button(vk: u32) -> Option<MouseButton> {
    match vk {
        0xA6 => Some(MouseButton::Back),
        0xA7 => Some(MouseButton::Forward),
        _ => None,
    }
}

// Pass our injected input and other programs' injected moves through.
// Capture other programs' buttons and wheels while controlling a sub.
unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(null_mut(), code, message, data);
    }
    let event = &*(data as *const MSLLHOOKSTRUCT);
    if passes_mouse(event.flags & LLMHF_INJECTED != 0, event.dwExtraInfo, message as u32) {
        return CallNextHookEx(null_mut(), code, message, data);
    }
    let captured = CAPTURE.with_borrow(|capture| {
        let Some(c) = capture else {
            return false;
        };
        let kind = message as u32;
        let wheel = (event.mouseData >> 16) as i16 as f64 / 120.0;
        let ev = match kind {
            WM_MOUSEMOVE => {
                // The move is measured from where the cursor really is, not from the park
                // spot: a move this hook lets through (injected by another program or a
                // device utility) shifts the cursor, and measuring from the park spot then
                // added that shift to every later move, pinning the other computer's cursor
                // in one corner. The cursor goes back to the park spot when it drifted.
                let mut at = POINT { x: c.park.0, y: c.park.1 };
                if GetCursorPos(&mut at) == 0 {
                    at = POINT { x: c.park.0, y: c.park.1 };
                }
                if (at.x, at.y) != c.park {
                    SetCursorPos(c.park.0, c.park.1);
                }
                let (dx, dy) = motion_from(event.pt.x, event.pt.y, at.x, at.y);
                Some(InputEvent::Motion { dx, dy })
            }
            WM_MOUSEWHEEL => Some(InputEvent::Scroll { dx: 0.0, dy: wheel }),
            // The wire uses positive left, Windows uses positive right.
            WM_MOUSEHWHEEL => Some(InputEvent::Scroll {
                dx: -wheel,
                dy: 0.0,
            }),
            _ => {
                let button = match kind {
                    WM_LBUTTONDOWN | WM_LBUTTONUP => Some(MouseButton::Left),
                    WM_RBUTTONDOWN | WM_RBUTTONUP => Some(MouseButton::Right),
                    WM_MBUTTONDOWN | WM_MBUTTONUP => Some(MouseButton::Middle),
                    WM_XBUTTONDOWN | WM_XBUTTONUP => match event.mouseData >> 16 {
                        1 => Some(MouseButton::Back),
                        2 => Some(MouseButton::Forward),
                        _ => None,
                    },
                    _ => None,
                };
                button.map(|button| InputEvent::Button {
                    button,
                    down: matches!(
                        kind,
                        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
                    ),
                })
            }
        };
        if let Some(ev) = ev {
            let _ = c.sink.send(ev);
        }
        true
    });
    if captured {
        1
    } else {
        CallNextHookEx(null_mut(), code, message, data)
    }
}
// Pass only our injected keys through; capture other programs' keys for the sub.
unsafe extern "system" fn keyboard_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(null_mut(), code, message, data);
    }
    let event = &*(data as *const KBDLLHOOKSTRUCT);
    if passes_key(event.flags & LLKHF_INJECTED != 0, event.dwExtraInfo) {
        return CallNextHookEx(null_mut(), code, message, data);
    }
    let captured = CAPTURE.with_borrow(|capture| {
        let Some(c) = capture else {
            return false;
        };
        if let Some(button) = browser_nav_button(event.vkCode) {
            let _ = c.sink.send(InputEvent::Button {
                button,
                down: event.flags & LLKHF_UP == 0,
            });
        } else if let Some(usage) = keymap::windows_key_to_hid(
            event.vkCode as u16,
            keymap::ScanCode::new(event.scanCode as u16, event.flags & LLKHF_EXTENDED != 0),
        ) {
            let _ = c.sink.send(InputEvent::Key {
                usage,
                down: event.flags & LLKHF_UP == 0,
            });
        }
        true
    });
    if captured {
        1
    } else {
        CallNextHookEx(null_mut(), code, message, data)
    }
}
fn send_release_plan(plan: &[KeyStep]) {
    let key = |vk: u16, up: bool| {
        let extended = matches!(vk, VK_RCONTROL | VK_RMENU | VK_LWIN | VK_RWIN);
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 } | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 },
                    time: 0,
                    dwExtraInfo: OWN_INPUT,
                },
            },
        }
    };
    let mut inputs = Vec::new();
    for step in plan {
        match *step {
            KeyStep::Up(vk) => inputs.push(key(vk, true)),
            KeyStep::Tap(vk) => {
                inputs.push(key(vk, false));
                inputs.push(key(vk, true));
            }
        }
    }
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        log::debug!("releasing held modifiers: SendInput {sent}/{}", inputs.len());
    }
}
fn restore_cursors() {
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0);
    }
}
fn hide_cursors() {
    // SetSystemCursor takes ownership of each cursor.
    for id in [
        OCR_NORMAL,
        OCR_IBEAM,
        OCR_WAIT,
        OCR_CROSS,
        OCR_UP,
        OCR_SIZENWSE,
        OCR_SIZENESW,
        OCR_SIZEWE,
        OCR_SIZENS,
        OCR_SIZEALL,
        OCR_NO,
        OCR_HAND,
        OCR_APPSTARTING,
        OCR_HELP,
    ] {
        unsafe {
            let and = [0xffu8; 128];
            let xor = [0u8; 128];
            let cursor = CreateCursor(
                null_mut(),
                0,
                0,
                32,
                32,
                and.as_ptr().cast(),
                xor.as_ptr().cast(),
            );
            if !cursor.is_null() && SetSystemCursor(cursor, id) == 0 {
                DestroyCursor(cursor);
            }
        }
    }
}
enum Command {
    Start(Sender<InputEvent>, Sender<()>),
    Stop(Sender<()>),
    Quit,
}
fn is_default_desktop(name: &str) -> bool {
    name.eq_ignore_ascii_case("Default")
}

/// Fail closed if the input desktop cannot be opened or its name cannot be read.
fn input_desktop_ready() -> bool {
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if desktop.is_null() {
            return false;
        }
        let mut name = [0u16; 256];
        let mut needed = 0;
        let read = GetUserObjectInformationW(
            desktop,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            std::mem::size_of_val(&name) as u32,
            &mut needed,
        );
        CloseDesktop(desktop);
        if read == 0 {
            return false;
        }
        let Some(end) = name.iter().position(|&c| c == 0) else { return false };
        String::from_utf16(&name[..end]).is_ok_and(|name| is_default_desktop(&name))
    }
}

struct WindowsPlatform {
    commands: Sender<Command>,
    thread_id: u32,
    handle: Mutex<Option<JoinHandle<()>>>,
    scroll: Mutex<(f64, f64)>,
    edges_allowed: AtomicBool,
    desktop_ready: Mutex<Option<(Instant, bool)>>,
}
impl WindowsPlatform {
    fn new() -> anyhow::Result<Self> {
        restore_cursors();
        let (commands, receive) = mpsc::channel();
        let (ready, initialized) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("network-input-hooks".into())
            .stack_size(WORKER_STACK)
            .spawn(move || unsafe {
                // The executable manifest sets PerMonitorV2 for all native threads.
                let mut message: MSG = std::mem::zeroed();
                PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
                let _wake = crate::wake::Listener::new().map_err(|e| {
                    log::warn!("wake and unlock notices unavailable: {e}");
                });
                let module = GetModuleHandleW(null());
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
                let mut keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                if mouse.is_null() || keyboard.is_null() {
                    let error = std::io::Error::last_os_error();
                    if !mouse.is_null() {
                        UnhookWindowsHookEx(mouse);
                    }
                    if !keyboard.is_null() {
                        UnhookWindowsHookEx(keyboard);
                    }
                    let _ = ready.send(Err(error));
                    return;
                }
                let _ = ready.send(Ok(GetCurrentThreadId()));
                'messages: while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    while let Ok(command) = receive.try_recv() {
                        match command {
                            Command::Start(sink, ack) => {
                                CAPTURE.with_borrow_mut(|c| *c = None);
                                // Low-level hooks run newest first. A program that hooked the
                                // keyboard after this one (a preview tool on Space, a hotkey
                                // tool) saw the keys meant for the sub before they were taken,
                                // and could act on them here or keep them from the sub. Hooking
                                // again puts this hook first; the new one is in place before the
                                // old one goes, so no key slips between them.
                                let fresh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                                if !fresh.is_null() {
                                    UnhookWindowsHookEx(keyboard);
                                    keyboard = fresh;
                                }
                                let park = (
                                    GetSystemMetrics(SM_CXSCREEN) / 2,
                                    GetSystemMetrics(SM_CYSCREEN) / 2,
                                );
                                crate::edge::platform::place(park.0 as f64, park.1 as f64);
                                hide_cursors();
                                // Include modifiers already held when the cursor crossed.
                                let mut held = Vec::new();
                                for (vk, usage) in [
                                    (VK_LCONTROL, 0xe0),
                                    (VK_LSHIFT, 0xe1),
                                    (VK_LMENU, 0xe2),
                                    (VK_LWIN, 0xe3),
                                    (VK_RCONTROL, 0xe4),
                                    (VK_RSHIFT, 0xe5),
                                    (VK_RMENU, 0xe6),
                                    (VK_RWIN, 0xe7),
                                ] {
                                    if GetAsyncKeyState(vk as i32) < 0 {
                                        let _ = sink.send(InputEvent::Key { usage, down: true });
                                        held.push(vk);
                                    }
                                }
                                CAPTURE.with_borrow_mut(|c| *c = Some(Capture { sink, park }));
                                // The hook swallows their key-up from now on, so release them
                                // here. SendInput waits for this thread's own hook, so it runs on
                                // another thread; injected events pass the hook.
                                let plan = release_plan(&held);
                                if !plan.is_empty() {
                                    let _ = thread::Builder::new()
                                        .name("flock-release-held".into())
                                        .spawn(move || send_release_plan(&plan));
                                }
                                let _ = ack.send(());
                            }
                            Command::Stop(ack) => {
                                CAPTURE.with_borrow_mut(|c| *c = None);
                                restore_cursors();
                                let _ = ack.send(());
                            }
                            Command::Quit => break 'messages,
                        }
                    }
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                CAPTURE.with_borrow_mut(|c| *c = None);
                UnhookWindowsHookEx(mouse);
                UnhookWindowsHookEx(keyboard);
                restore_cursors();
            })?;
        match initialized.recv()? {
            Ok(thread_id) => Ok(Self {
                commands,
                thread_id,
                handle: Mutex::new(Some(handle)),
                scroll: Mutex::new((0.0, 0.0)),
                edges_allowed: AtomicBool::new(false),
                desktop_ready: Mutex::new(None),
            }),
            Err(error) => {
                let _ = handle.join();
                Err(error.into())
            }
        }
    }
    fn command(&self, command: Command) -> anyhow::Result<()> {
        self.commands.send(command)?;
        anyhow::ensure!(
            unsafe { PostThreadMessageW(self.thread_id, WM_APP, 0, 0) } != 0,
            "Cannot wake input hook thread"
        );
        Ok(())
    }
}
fn mouse_input(flags: u32, data: i32, dx: i32, dy: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    }
}
// Only the Hangul bit changes; the IME's other conversion flags stay intact.
fn conversion_with_hangul(conv: usize, korean: bool) -> Option<usize> {
    const HANGUL: usize = IME_CMODE_HANGUL as usize;
    if (conv & HANGUL != 0) == korean { return None; }
    Some(if korean { conv | HANGUL } else { conv & !HANGUL })
}

// Query the foreground thread's IME, rather than this background thread's layout.
fn foreground_ime() -> Option<(windows_sys::Win32::Foundation::HWND, bool)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() { return None; }
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(hwnd, null_mut()));
        let korean = layout as usize & 0xffff == 0x0412;
        if !korean { return Some((null_mut(), false)); }
        let ime = ImmGetDefaultIMEWnd(hwnd);
        if ime.is_null() { return None; }
        Some((ime, true))
    }
}

const IMC_GETCONVERSIONMODE: WPARAM = 1;
const IMC_SETCONVERSIONMODE: WPARAM = 2;

fn ime_conversion(ime: windows_sys::Win32::Foundation::HWND) -> Option<usize> {
    let mut result = 0;
    let sent = unsafe { SendMessageTimeoutW(ime, WM_IME_CONTROL, IMC_GETCONVERSIONMODE, 0, SMTO_ABORTIFHUNG, 100, &mut result) };
    (sent != 0).then_some(result)
}

impl Platform for WindowsPlatform {
    fn input_mode(&self) -> Option<bool> {
        let (ime, korean) = foreground_ime()?;
        if !korean { return Some(false); }
        Some(ime_conversion(ime)? & IME_CMODE_HANGUL as usize != 0)
    }
    fn set_input_mode(&self, korean: bool) {
        let Some((ime, true)) = foreground_ime() else { return; };
        let Some(conv) = ime_conversion(ime) else { return; };
        let Some(next) = conversion_with_hangul(conv, korean) else { return; };
        let mut result = 0;
        unsafe { SendMessageTimeoutW(ime, WM_IME_CONTROL, IMC_SETCONVERSIONMODE, next as isize, SMTO_ABORTIFHUNG, 100, &mut result); }
    }

    fn os(&self) -> Os {
        Os::Windows
    }
    fn displays(&self) -> Vec<Rect> {
        displays()
    }
    fn cursor(&self) -> Option<(f64, f64)> {
        // Not gated on `edges_allowed`: a controlled computer needs the cursor to find the
        // way back. Outgoing edges stay blocked by `app_drives_edges` and `start_capture`.
        crate::edge::platform::cursor()
    }
    fn warp(&self, x: f64, y: f64) {
        crate::edge::platform::place(x, y);
    }
    fn control_down(&self) -> bool {
        crate::edge::platform::control_down()
    }
    fn clipboard_text(&self) -> Option<String> {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }
    fn set_clipboard_text(&self, text: &str) {
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            let _ = clipboard.set_text(text);
        }
    }
    fn clipboard_files(&self) -> Vec<PathBuf> {
        arboard::Clipboard::new()
            .ok()
            .and_then(|mut c| c.get().file_list().ok())
            .unwrap_or_default()
    }
    fn set_clipboard_files(&self, files: &[PathBuf]) {
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            let _ = clipboard.set().file_list(files);
        }
    }
    fn clipboard_image_png(&self) -> Option<Vec<u8>> {
        let image = arboard::Clipboard::new().ok()?.get_image().ok()?;
        encode_png(image.width, image.height, &image.bytes)
    }
    fn set_clipboard_image_png(&self, data: &[u8]) {
        let Some((width, height, bytes)) = decode_png(data) else { return };
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            let _ = clipboard.set_image(arboard::ImageData { width, height, bytes: bytes.into() });
        }
    }
    fn image_file_paste(&self) -> bool { true }
    fn set_clipboard_image_and_file(&self, png: &[u8], file: &std::path::Path) {
        if let Err(error) = publish_image_and_file(png, file) {
            log::warn!("publishing received PNG and file: {error:#}");
            self.set_clipboard_image_png(png);
        }
    }
    fn received_dir(&self) -> Option<PathBuf> {
        received_dir()
    }
    fn ready(&self) -> Result<(), String> {
        let mut cached = self.desktop_ready.lock().unwrap();
        let ready = match *cached {
            Some((checked, ready)) if checked.elapsed() < Duration::from_millis(250) => ready,
            _ => {
                let ready = input_desktop_ready();
                *cached = Some((Instant::now(), ready));
                ready
            }
        };
        if ready {
            Ok(())
        } else {
            Err("The screen is locked or a secure desktop (UAC) is shown".into())
        }
    }
    fn start_capture(&self, sink: Sender<InputEvent>) -> anyhow::Result<()> {
        anyhow::ensure!(self.edges_allowed.load(Ordering::Acquire), "Network edge crossing is paused");
        let (ack, done) = mpsc::channel();
        self.command(Command::Start(sink, ack))?;
        done.recv()?;
        Ok(())
    }
    fn stop_capture(&self) {
        let (ack, done) = mpsc::channel();
        if self.command(Command::Stop(ack)).is_ok() {
            let _ = done.recv();
        }
    }
    fn inject(&self, event: &InputEvent) {
        let mut storage = [INPUT::default(); 2];
        let mut count = 0;
        let mut push = |input| { storage[count] = input; count += 1; };
        match *event {
            InputEvent::Motion { dx, dy } => {
                let Some((x, y)) = crate::edge::platform::cursor() else {
                    return;
                };
                let Some((x, y)) = flock_net::geometry::clamp(&self.displays(), x + dx, y + dy)
                else {
                    return;
                };
                unsafe {
                    let normalize = flock_net::windows_input::absolute_coordinate;
                    push(mouse_input(
                        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        0,
                        normalize(
                            x,
                            GetSystemMetrics(SM_XVIRTUALSCREEN),
                            GetSystemMetrics(SM_CXVIRTUALSCREEN),
                        ),
                        normalize(
                            y,
                            GetSystemMetrics(SM_YVIRTUALSCREEN),
                            GetSystemMetrics(SM_CYVIRTUALSCREEN),
                        ),
                    ));
                }
            }
            InputEvent::Button { button, down } => {
                let (press, release, data) = match button {
                    MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                    MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                    MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                    MouseButton::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
                    MouseButton::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
                };
                push(mouse_input(if down { press } else { release }, data, 0, 0));
            }
            InputEvent::Scroll { dx, dy } => {
                let mut scroll = self.scroll.lock().unwrap();
                let (horizontal, vertical) = &mut *scroll;
                for (remainder, notches, flag) in [
                    (horizontal, -dx, MOUSEEVENTF_HWHEEL),
                    (vertical, dy, MOUSEEVENTF_WHEEL),
                ] {
                    let amount = flock_net::windows_input::wheel_units(remainder, notches);
                    if amount != 0 {
                        push(mouse_input(flag, amount, 0, 0));
                    }
                }
            }
            InputEvent::Key { usage, down } => {
                // Lang1 (the Korean/English key) goes as VK_HANGUL with scan code 0x72.
                let Some(key) = flockswitch::key_inject::key_fields(usage, down) else {
                    return;
                };
                push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: key.vk,
                            wScan: key.scan,
                            dwFlags: key.flags,
                            time: 0,
                            dwExtraInfo: OWN_INPUT,
                        },
                    },
                });
            }
        }
        let inputs = &storage[..count];
        if !inputs.is_empty() {
            let sent = unsafe {
                SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    std::mem::size_of::<INPUT>() as i32,
                )
            };
            if sent != inputs.len() as u32 {
                log::debug!("SendInput blocked or incomplete: {sent}/{}", inputs.len());
            }
        }
    }
}
impl Drop for WindowsPlatform {
    fn drop(&mut self) {
        let _ = self.command(Command::Quit);
        if let Some(handle) = self.handle.lock().unwrap().take() {
            let _ = handle.join();
        }
        restore_cursors();
    }
}
/// Builds a top-down DIBV5 with explicit BGRA masks and sRGB colour space.
fn image_dib(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    let size = width.checked_mul(height)?.checked_mul(4)?;
    if w == 0 || h == 0 || rgba.len() != size { return None; }
    let mut dib = vec![0u8; 124usize.checked_add(size)?];
    dib[0..4].copy_from_slice(&124u32.to_le_bytes());
    dib[4..8].copy_from_slice(&w.to_le_bytes());
    dib[8..12].copy_from_slice(&(-h).to_le_bytes());
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&32u16.to_le_bytes());
    dib[16..20].copy_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
    dib[20..24].copy_from_slice(&u32::try_from(size).ok()?.to_le_bytes());
    for (offset, mask) in [(40, 0x00ff0000u32), (44, 0x0000ff00), (48, 0x000000ff), (52, 0xff000000)] {
        dib[offset..offset + 4].copy_from_slice(&mask.to_le_bytes());
    }
    dib[56..60].copy_from_slice(&0x73524742u32.to_le_bytes()); // LCS_sRGB
    dib[108..112].copy_from_slice(&4u32.to_le_bytes()); // LCS_GM_IMAGES
    for (src, dst) in rgba.as_chunks::<4>().0.iter().zip(dib[124..].as_chunks_mut::<4>().0.iter_mut()) {
        dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
    }
    Some(dib)
}

/// DROPFILES has a 20-byte header followed by a double-null-terminated UTF-16 list.
fn image_dropfiles(path: &[u16]) -> Vec<u8> {
    let mut bytes = vec![0u8; 20];
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
    bytes.extend(path.iter().chain([0u16, 0].iter()).flat_map(|c| c.to_le_bytes()));
    bytes
}

/// Transfers all three formats in one clipboard session; Windows owns accepted handles.
fn publish_image_and_file(png: &[u8], file: &std::path::Path) -> anyhow::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        System::{DataExchange::*, Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE}},
    };
    struct Memory(HGLOBAL);
    impl Memory {
        fn new(bytes: &[u8]) -> anyhow::Result<Self> {
            let memory = Self(unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) });
            anyhow::ensure!(!memory.0.is_null(), "cannot allocate clipboard memory");
            let ptr = unsafe { GlobalLock(memory.0) };
            anyhow::ensure!(!ptr.is_null(), "cannot lock clipboard memory");
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
                GlobalUnlock(memory.0);
            }
            Ok(memory)
        }
        fn publish(&mut self, format: u32) -> anyhow::Result<()> {
            anyhow::ensure!(!unsafe { SetClipboardData(format, self.0) }.is_null(), "cannot publish clipboard format {format}");
            self.0 = null_mut();
            Ok(())
        }
    }
    impl Drop for Memory {
        fn drop(&mut self) { if !self.0.is_null() { unsafe { GlobalFree(self.0); } } }
    }
    let (width, height, rgba) = decode_png(png).ok_or_else(|| anyhow::anyhow!("invalid received PNG"))?;
    let dib = image_dib(width, height, &rgba).ok_or_else(|| anyhow::anyhow!("invalid image size"))?;
    let path: Vec<u16> = file.as_os_str().encode_wide().collect();
    anyhow::ensure!(file.is_absolute() && !path.contains(&0), "invalid PNG file path");
    let mut dib = Memory::new(&dib)?;
    let mut png_data = Memory::new(png)?;
    let mut files = Memory::new(&image_dropfiles(&path))?;
    let format = unsafe { RegisterClipboardFormatW(windows_sys::w!("PNG")) };
    anyhow::ensure!(format != 0, "cannot register PNG format");
    // A real owner is required: EmptyClipboard with a null owner prevents SetClipboardData.
    let owner = unsafe { CreateWindowExW(0, windows_sys::w!("STATIC"), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null()) };
    anyhow::ensure!(!owner.is_null(), "cannot create clipboard owner");
    struct Session(windows_sys::Win32::Foundation::HWND, bool);
    impl Drop for Session {
        fn drop(&mut self) { unsafe { if self.1 { CloseClipboard(); } DestroyWindow(self.0); } }
    }
    let mut session = Session(owner, false);
    // Other applications may briefly hold the clipboard. Retry until a bounded deadline.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if unsafe { OpenClipboard(owner) } != 0 { session.1 = true; break; }
        anyhow::ensure!(Instant::now() < deadline, "clipboard is busy");
        thread::sleep(Duration::from_millis(10));
    }
    anyhow::ensure!(unsafe { EmptyClipboard() } != 0, "cannot empty clipboard");
    dib.publish(17)?; // CF_DIBV5
    png_data.publish(format)?;
    files.publish(15)?; // CF_HDROP
    Ok(())
}

/// RGBA pixels as a PNG file.
fn encode_png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}
/// A PNG file as width, height and RGBA pixels.
fn decode_png(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (width, height) = (info.width as usize, info.height as usize);
    let rgba = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgba, png::BitDepth::Eight) => buf,
        (png::ColorType::Rgb, png::BitDepth::Eight) => {
            buf.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect()
        }
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
            buf.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()
        }
        (png::ColorType::Grayscale, png::BitDepth::Eight) => {
            buf.iter().flat_map(|&g| [g, g, g, 255]).collect()
        }
        _ => return None,
    };
    Some((width, height, rgba))
}
/// Start the tray executable, which takes its usual single-instance lock.
pub fn launch_background() -> anyhow::Result<()> {
    crate::update::hidden(&std::env::current_exe()?.to_string_lossy()).arg("tray").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_image_payloads_are_top_down_bgra_and_wide_dropfiles() {
        let dib = image_dib(1, 2, &[1, 2, 3, 255, 4, 5, 6, 128]).unwrap();
        assert_eq!(&dib[..4], &124u32.to_le_bytes());
        assert_eq!(&dib[8..12], &(-2i32).to_le_bytes());
        assert_eq!(&dib[14..16], &32u16.to_le_bytes());
        assert_eq!(&dib[52..56], &0xff000000u32.to_le_bytes());
        assert_eq!(&dib[56..60], &0x73524742u32.to_le_bytes());
        assert_eq!(&dib[124..], &[3, 2, 1, 255, 6, 5, 4, 128]);
        assert!(image_dib(0, 2, &[]).is_none());
        assert!(image_dib(1, 2, &[0; 4]).is_none());
        let path: Vec<u16> = "C:\\받음\\image 🐳.png".encode_utf16().collect();
        let drop = image_dropfiles(&path);
        assert_eq!(&drop[..4], &20u32.to_le_bytes());
        assert_eq!(&drop[16..20], &1u32.to_le_bytes());
        let decoded: Vec<u16> = drop[20..].as_chunks::<2>().0.iter().map(|v| u16::from_le_bytes([v[0], v[1]])).collect();
        assert_eq!(&decoded[..path.len()], path);
        assert_eq!(&decoded[path.len()..], &[0, 0]);
    }

    #[test]
    fn mouse_passes_only_own_injected_input_and_other_injected_moves() {
        for message in [WM_MOUSEMOVE, WM_XBUTTONDOWN, WM_MOUSEWHEEL] {
            for extra in [0, OWN_INPUT] {
                assert!(!passes_mouse(false, extra, message));
            }
            assert!(passes_mouse(true, OWN_INPUT, message));
        }
        assert!(passes_mouse(true, 0, WM_MOUSEMOVE));
        assert!(!passes_mouse(true, 0, WM_XBUTTONDOWN));
        assert!(!passes_mouse(true, 0, WM_MOUSEWHEEL));
    }
    #[test]
    fn key_passes_only_own_injected_input() {
        assert!(passes_key(true, OWN_INPUT));
        assert!(!passes_key(true, 0));
        assert!(!passes_key(false, OWN_INPUT));
        assert!(!passes_key(false, 0));
    }
    #[test]
    fn browser_navigation_keys_map_to_mouse_buttons() {
        assert_eq!(browser_nav_button(0xA6), Some(MouseButton::Back));
        assert_eq!(browser_nav_button(0xA7), Some(MouseButton::Forward));
        for vk in [0, 0x25, 0x41, 0xA5, 0xA8] {
            assert_eq!(browser_nav_button(vk), None);
        }
    }
    #[test]
    fn moves_are_measured_from_the_cursor_and_capped() {
        assert_eq!(motion_from(105, 98, 100, 100), (5.0, -2.0));
        // A cursor that drifted away from the park spot adds nothing to the move.
        assert_eq!(motion_from(3003, 2001, 3000, 2000), (3.0, 1.0));
        assert_eq!(motion_from(5000, -5000, 0, 0), (400.0, -400.0));
    }
    #[test]
    fn only_default_desktop_accepts_input() {
        for name in ["Default", "default", "DEFAULT", "dEfAuLt"] {
            assert!(is_default_desktop(name), "{name:?}");
        }
        for name in ["", "Winlogon", "Disconnect", "Secure", "DefaultExtra", " Default", "Default "] {
            assert!(!is_default_desktop(name), "{name:?}");
        }
    }
    #[test]
    fn png_round_trip() {
        let pixels: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
        let png = encode_png(2, 3, &pixels).unwrap();
        assert_eq!(decode_png(&png), Some((2, 3, pixels)));
        assert_eq!(decode_png(b"not a png"), None);
    }
    #[test]
    fn effect_settings_follow_the_master() {
        let mut master = Config::default();
        master.edges.anim_style = crate::config::EdgeAnimStyle::Bar;
        master.locate.on = true;
        let app = app_settings(&master);
        let mut sub = Config::default();
        apply_app_settings(&mut sub, &app);
        assert_eq!(sub.edges.anim_style, crate::config::EdgeAnimStyle::Bar);
        assert_eq!(sub.edges.effects, master.edges.effects);
        assert_eq!(sub.locate, master.locate);
        // Haptics follow the master; edge channels and ownership stay local.
        let mut old = app.clone();
        old["haptics"] = json!({ "intensity": 60 });
        old["edges"]["left"] = json!(2);
        let mut sub = Config::default();
        apply_app_settings(&mut sub, &old);
        assert_eq!(sub.edges, master.edges);
        assert_eq!(sub.haptics.intensity, 60);
        sub.edges.on = true;
        sub.edges.right = 3;
        apply_app_settings(&mut sub, &old);
        assert!(sub.edges.on);
        assert_eq!(sub.edges.right, 3);
        for key in OWN_EDGE_KEYS { assert!(app["edges"].get(key).is_none()); }
        assert_eq!(sub.buttons, master.buttons);
        assert_eq!(sub.hotkeys, master.hotkeys);
    }
    #[test]
    fn master_sharing_settings_keep_the_subs_administrator_policy() {
        let mut master = Config::default();
        master.network.share_images = true;
        master.network.share_files = true;
        master.network.sync_input_mode = false;
        master.network.policy = flock_net::SharePolicy { text: false, files: true, images: true };
        let settings = flock_net::MasterSettings::of(&master.network, "master");
        let mut sub = Config::default();
        sub.network.policy.images = true;
        settings.apply_to(&mut sub.network);
        assert!(sub.network.share_images && sub.network.share_files);
        assert!(!sub.network.sync_input_mode);
        assert_eq!(sub.network.policy, flock_net::SharePolicy { text: false, files: false, images: true });
        assert!(sub.network.sends_images() && sub.network.receives_images());
        assert!(!sub.network.sends_files() && !sub.network.receives_files());
    }

    #[test]
    fn logitech_owner_pauses_immediate_and_delayed_network_edges() {
        for delay in [0, 500] {
            let mut c = Config::default();
            c.network.on = true;
            c.network.notice_accepted = true;
            c.network.share_clipboard = true;
            c.network.cross_delay_ms = delay;
            c.edges.on = true;
            let shared = Shared::new(c);
            let runtime = runtime_config(&shared);
            assert!(runtime.on && runtime.app_drives_edges && runtime.share_clipboard);
            assert!(!shared.config().network_edges_allowed());
        }
    }
    #[test]
    fn network_state_text_source() {
        let mut config = Config::default();
        config.network.on = true;
        config.network.notice_accepted = true;
        config.network.peers.push(flock_net::PeerConfig { id: "p1".into(), name: "Laptop".into(), ..Default::default() });
        let status = |mode: &str, peer: Option<&str>| flock_net::Status {
            running: true,
            me: flock_net::MeStatus { id: String::new(), name: String::new(), port: 0, error: None, can_send: true, displays: vec![] },
            discovered: vec![],
            peers: vec![],
            state: flock_net::StateStatus { mode: mode.into(), peer: peer.map(Into::into) },
            pairing: None,
            transfer: None,
            following: None,
            layout: vec![],
            reconnecting: false,
            keys: Default::default(), key_check: None,
        };
        assert_eq!(NetState::of(&config, None), NetState::Off);
        assert_eq!(NetState::of(&config, Some(&status("local", None))), NetState::Idle);
        assert_eq!(NetState::of(&config, Some(&status("controlling", Some("p1")))), NetState::Controlling("Laptop".into()));
        assert_eq!(NetState::of(&config, Some(&status("controlled", Some("p1")))), NetState::Controlled("Laptop".into()));
        config.network.on = false;
        assert_eq!(NetState::of(&config, Some(&status("local", None))), NetState::Off);
    }
}

#[cfg(test)]
mod input_mode_tests {
    use super::conversion_with_hangul;

    #[test]
    fn hangul_conversion_preserves_other_bits_and_skips_unchanged_modes() {
        for other in [0, 2, 0x18, usize::MAX & !1] {
            assert_eq!(conversion_with_hangul(other, false), None);
            assert_eq!(conversion_with_hangul(other, true), Some(other | 1));
            assert_eq!(conversion_with_hangul(other | 1, true), None);
            assert_eq!(conversion_with_hangul(other | 1, false), Some(other));
        }
    }
}
