//! flockswitch - use a spare Logitech mouse button as an Easy-Switch key that moves the
//! mouse and its companion keyboard to another computer together.

// No console window when started from Explorer or at login; command-line use attaches
// to the parent console instead (see `attach_console`).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod backup;
mod config;
mod device;
mod edge;
mod engine;
mod hidpp;
mod hotkey;
mod i18n;
mod icon;
mod net;
mod overlay;
mod overlay_render;
mod settings_logic;
mod settings_ui;
mod shared;
mod share_policy;
mod store;
mod tray;
mod update;
mod wake;

use anyhow::{bail, Result};
use config::Config;
use engine::Engine;
use shared::Shared;
use std::path::PathBuf;
use std::sync::Arc;

const USAGE: &str = "\
flockswitch - share input over the network or switch Logitech channels

USAGE:
    flockswitch              start in the notification area (default)
    flockswitch settings     open the settings window
    flockswitch run          run without an icon, logging to the terminal
    flockswitch list         show Logitech devices and channels
    flockswitch switch <N>   switch following devices to channel N (1-3)
    flockswitch config       print the config file path (created on first use)
    flockswitch quit         ask the running flockswitch to quit
    flockswitch uninstall    remove start-at-login and all settings (also quits the running
                             flockswitch), then delete the program file/folder yourself
    flockswitch set <key> <value>
                            change a setting, e.g.
                              set buttons wheel_mode,gesture   buttons that switch (also: middle)
                              set channels 1,2      channels to cycle through (every button;
                                                    one channel = always go there)
                              set gesture.channels 3           one button: wheel_mode / gesture / middle
                              set follow all        devices that move along (all, none, or B366,MX Keys)
                              set trigger_device auto
                              set network.on true             share over the network
                              set network.name \"My Mac\"      this computer's name
                              set network.port 47160          the port
                              set enabled true|false
                              set keep_wheel_mode true         put the wheel back (ratchet or free) when the
                                                    mouse comes back (with the wheel_mode button)
                              set hotkeys true      keyboard shortcuts on (any keyboard)
                              set hotkey.2 ctrl+alt+2          shortcut for channel 2 (none = off)
                              set edges true        switch when the cursor rests at a screen edge
                              set edge.right 2      the channel of that edge (left/right/top/bottom; none = off)
                              set edge.dwell 500    how long the cursor must rest there (ms)
                              set edge.cursor true  put the cursor at that edge when the mouse comes back
                              set edge.control true wait only while Control is held
                              set edge.anim ring    none, ring, semicircle, bar, pulse, laser, vortex, scan, liquid, random
                              set edge.ring.color #FFCC00      each effect's own colour (ring, semicircle, bar, pulse,
                                                               laser, vortex, scan, liquid)
                              set edge.ring.size 125           its size in percent (50-200)
                              set edge.bar.direction both      clockwise, counterclockwise, both (ring, semicircle, bar)
                              set edge.ring.shrink true        shrink instead of draining (ring, semicircle)
                              set edge.anim_color #FFCC00      the same for the chosen effect (every effect when none
                                                               or random is chosen); also anim_size, anim_direction,
                                                               anim_shrink
                              set haptics.switch true          a pulse as the mouse leaves (mice with a motor)
                              set haptics.arrive true          a pulse when the mouse is back
                              set haptics.edge true            pulses while waiting at a screen edge
                              set haptics.progressive true     those pulses get faster and stronger
                              set haptics.intensity 75         strength 1-100% (0 = as Logi Options+ sets it)
                              set haptics.switch_waveform 7    pulse 0-14, 27 or random (also arrive_waveform;
                                                    edge_waveform is the even pattern at an edge)
                              set locate true       show where the cursor is
                              set locate.style ring            ring, radar, spotlight, random
                              set locate.color #FFCC00         the colour of the highlight
                              set locate.size 125              its size in percent (50-200)
                              set locate.hotkey ctrl+alt+l     its shortcut (none = off)
                              set locate.arrival true          when the mouse arrives from another computer
                              set locate.shake true            when the mouse is shaken
                              set locate.shake_time 1000       how long it must be shaken (ms, 200-5000)
                              set locate.shake_key ctrl        a key held while shaking (none, ctrl, alt, shift)
                              set check_updates true           look for a new version at start and daily
                              set auto_update true             install it and restart (false = only show it)
    flockswitch help

Set RUST_LOG=debug for more detail.";

/// Port used only as a lock so two copies never react to the same button press.
/// Keep the 1.x single-instance port so upgrades share one running app.
const INSTANCE_PORT: u16 = 47_851;
/// The program's name: login item, message boxes, settings header.
pub const APP_NAME: &str = "flockswitch";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        attach_console();
    }
    // The long-running modes take the single-instance lock before touching the log, so
    // a second copy does not wipe the running copy's log file.
    let tray_mode = args.is_empty() || args[0] == "tray";
    let _lock = if tray_mode || args[0] == "run" {
        match single_instance() {
            Some(lock) => Some(lock),
            None if tray_mode => match already_running(args.iter().any(|a| a == tray::LOGIN_ARG)) {
                Some(lock) => Some(lock),
                None => std::process::exit(0),
            },
            None => {
                eprintln!("error: {}", i18n::texts().already_running);
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    // Screenshot mode (FLOCKSWITCH_SHOTS) never touches the real settings folder.
    let shots = args.first().map(String::as_str) == Some("settings") && settings_ui::shots_dir().is_some();
    if !shots {
        Config::migrate_old_name();
    }
    // The settings window has no console when started from the menu: log to its own
    // file so a window that fails to open (graphics drivers) leaves a trace.
    let log_file = if shots {
        None
    } else if tray_mode {
        Some(log_path())
    } else if args.first().map(String::as_str) == Some("settings") {
        Some(log_path().with_file_name("settings.log"))
    } else {
        None
    };
    init_logging(log_file);
    // A panic (for example in a graphics driver) is written to the log, not only to a
    // console nobody sees.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
    if let Err(e) = real_main(&args) {
        log::error!("{e:#}");
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn real_main(args: &[String]) -> Result<()> {
    let cmd = args.first().map(String::as_str).unwrap_or("tray");
    match cmd {
        "tray" => {
            // Starts quietly in the notification area, the first time too: the icon's
            // menu and tooltip say what flockswitch needs and found, and open the settings.
            let shared = Arc::new(Shared::new(load_config()));
            tray::refresh_autostart();
            store::restart_after_update();
            update::remove_leftovers();
            tray::run(shared)
        }
        "run" => run_headless(),
        "settings" => {
            // One settings window at a time. Opening it again knocks on the open
            // window's port (one byte only for `update`), which brings that window to the front.
            let port = if settings_ui::shots_dir().is_some() { 0 } else { INSTANCE_PORT + 1 };
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            let fallback = std::env::var(settings_ui::RENDERER_ENV).is_ok();
            // A fallback relaunch waits for the failed window's process to let go.
            let tries = if fallback { 30 } else { 1 };
            let mut bind_error = None;
            let lock = (0..tries).find_map(|i| {
                if i > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                std::net::TcpListener::bind(addr).map_err(|e| bind_error = Some(e)).ok()
            });
            let Some(lock) = lock else {
                let reason = bind_error.map(|e| format!("{e} ({:?})", e.kind())).unwrap_or_default();
                if let Ok(mut knock) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(1)) {
                    log::info!("settings window already open ({addr}: {reason}); bringing it to the front");
                    // `settings update` also asks the open window for the General page.
                    if args.get(1).map(String::as_str) == Some("update") {
                        use std::io::Write;
                        let _ = knock.write_all(&[settings_ui::KNOCK_GENERAL]);
                    }
                    return Ok(());
                }
                // Nobody answers: the port is reserved (Hyper-V, WSL and Docker reserve
                // ranges) or blocked, so no window could ever open. Say so.
                let e = anyhow::anyhow!("cannot use {addr} for the settings window: {reason}");
                report_settings_failure(&e);
                return Err(e);
            };
            // `settings update` opens on the General tab, where the new version is.
            let update = args.get(1).map(String::as_str) == Some("update");
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| settings_ui::run(lock, update)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the settings window crashed")));
            match result {
                // If Direct3D could not start, try once more with OpenGL.
                Err(e) if !fallback => {
                    log::warn!("{e:#}; trying OpenGL");
                    settings_ui::relaunch_with_opengl()
                }
                // Nothing left to try: say so instead of failing silently.
                Err(e) => {
                    report_settings_failure(&e);
                    Err(e)
                }
                ok => ok,
            }
        }
        "keycheck" => {
            // One key check window at a time; asked again, the open one comes to the front.
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], INSTANCE_PORT + 2));
            let Some(lock) = std::net::TcpListener::bind(addr).ok() else {
                let _ = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(1));
                return Ok(());
            };
            settings_ui::keycheck_run(lock)
        }
        "list" => list(),
        "switch" => {
            let Some(n) = args.get(1).and_then(|s| s.parse::<u8>().ok()).filter(|n| (1..=3).contains(n)) else {
                bail!("usage: flockswitch switch <1|2|3>");
            };
            let mut engine = Engine::new(Arc::new(Shared::new(Config::load_or_create()?)))?;
            engine.scan()?;
            engine.switch_to(n)
        }
        "quit" => {
            if main_instance_running() {
                ask_running_copy(&shared::quit_request_path())?;
            }
            Ok(())
        }
        "uninstall" => {
            // A running tray app owns the button: it hands it back and uninstalls itself.
            if main_instance_running() {
                ask_running_copy(&shared::uninstall_request_path())?;
            } else {
                uninstall();
            }
            println!("Settings and start-at-login removed. Delete the flockswitch program to finish.");
            Ok(())
        }
        "config" => {
            Config::load_or_create()?;
            println!("{}", Config::path().display());
            Ok(())
        }
        "set" => {
            let (Some(key), Some(value)) = (args.get(1), args.get(2)) else {
                bail!("usage: flockswitch set <key> <value>  (see 'flockswitch help')");
            };
            let mut cfg = Config::load_or_create()?;
            cfg.set(key, value)?;
            cfg.save()?;
            println!("{key} = {value}  ({})", Config::path().display());
            Ok(())
        }
        "help" | "-h" | "--help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => bail!("unknown command '{other}'\n\n{USAGE}"),
    }
}

fn run_headless() -> Result<()> {
    let cfg = load_config();
    if !cfg.enabled {
        log::info!("disabled in {}", Config::path().display());
    }
    let shared = Arc::new(Shared::new(cfg));
    let s = shared.clone();
    ctrlc::set_handler(move || s.request_stop())?;
    edge::spawn(shared.clone());
    let network = net::spawn(shared.clone());
    let result = Engine::new(shared.clone()).and_then(|mut engine| engine.run());
    shared.request_stop();
    let _ = network.join();
    result
}

fn list() -> Result<()> {
    let cfg = Config::load_or_create()?;
    let mut engine = Engine::new(Arc::new(Shared::new(cfg.clone())))?;
    engine.scan()?;
    engine.describe();
    println!();
    for d in engine.devices().to_vec() {
        let ep = engine.endpoint(d.endpoint);
        let host = d
            .host_state(ep)?
            .map(|s| format!("channel {}/{}", s.current + 1, s.count))
            .unwrap_or_else(|| "not on this computer".into());
        // The trigger buttons this device has; "*" marks ones diverted right now, "+xy"
        // ones whose movement during a hold is diverted too (gestures).
        let buttons: Vec<String> = config::BUTTONS
            .iter()
            .filter_map(|&cid| match d.control_reporting(ep, cid) {
                Ok(Some(r)) => Some(format!(
                    "0x{cid:04X}{}{}",
                    if r.diverted { "*" } else { "" },
                    if r.raw_xy { "+xy" } else { "" }
                )),
                _ => None,
            })
            .collect();
        let trig = if buttons.is_empty() { String::new() } else { format!(", buttons {}", buttons.join(" ")) };
        // Haptic waveforms the device offers (MX Master 4), for the haptics.*_waveform settings.
        let haptics = match d.haptic_waveforms(ep) {
            Ok(Some(mask)) => {
                let ids: Vec<String> = (0..32).filter(|&i| mask & (1u32 << i) != 0).map(|i| i.to_string()).collect();
                format!(", haptic waveforms {}", ids.join(","))
            }
            _ => String::new(),
        };
        let kind = d.kind.map(|k| format!("{k:?}")).unwrap_or_else(|| "?".into());
        println!("  slot {:>3}  {:<28} {:<9} {host}{trig}{haptics}", d.index, d.label(), kind);
    }
    Ok(())
}

/// Loads the settings. A file that cannot be read is kept as config.invalid.toml and
/// the defaults are used, so a typo never stops the app from starting.
fn load_config() -> Config {
    match Config::load_or_create() {
        Ok(cfg) => cfg,
        Err(e) => {
            let path = Config::path();
            let backup = path.with_file_name("config.invalid.toml");
            log::warn!("{e:#}; using defaults (your file is kept as {})", backup.display());
            let _ = std::fs::rename(&path, &backup);
            let cfg = Config::default();
            let _ = cfg.save();
            cfg
        }
    }
}

/// Started while the tray app already runs. Starting it again is how people look
/// for it, so the same version opens the settings window, unless this copy was started
/// at login (`login`): then it quietly leaves. A different version (for example an
/// older one still set to start at login) is asked to quit, and this copy takes over,
/// so the version the user just started is the one that runs.
fn already_running(login: bool) -> Option<std::net::TcpListener> {
    let running = shared::load_status_file().version;
    if running == env!("CARGO_PKG_VERSION") {
        if !login {
            tray::open_settings_window();
        }
        return None;
    }
    let request = shared::quit_request_path();
    if let Some(dir) = request.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&request, b"");
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if let Some(lock) = single_instance() {
            return Some(lock);
        }
    }
    let _ = std::fs::remove_file(&request);
    show_message(i18n::texts().old_copy_running);
    None
}

/// A message the user sees, as a dialog: the app usually has no console.
pub fn show_message(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};
    let (text, title) = (wide(text), wide(APP_NAME));
    // Safety: both strings are zero-terminated and outlive the call.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
    }
}

/// `text` as the zero-terminated UTF-16 string Windows functions take.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Tells that the settings window cannot open, why, and where its log is.
pub fn report_settings_failure(e: &anyhow::Error) {
    let t = i18n::texts();
    let log = log_path().with_file_name("settings.log");
    show_message(&format!("{}\n\n{e:#}\n\n{} {}", t.settings_failed, t.details_in, log.display()));
}

/// Leaves a request file for the running tray app and waits for it to quit.
fn ask_running_copy(request: &std::path::Path) -> Result<()> {
    if let Some(dir) = request.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(request, b"")?;
    for _ in 0..150 {
        if !main_instance_running() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(request);
    bail!("flockswitch did not quit; quit it from the menu (or stop `flockswitch run`) and try again")
}

/// True when another copy (the tray app or `run`) holds the instance lock.
pub fn main_instance_running() -> bool {
    std::net::TcpListener::bind(("127.0.0.1", INSTANCE_PORT)).is_err()
}

/// Holds a loopback port for the life of the process; a second copy fails to bind.
fn single_instance() -> Option<std::net::TcpListener> {
    std::net::TcpListener::bind(("127.0.0.1", INSTANCE_PORT)).ok()
}

/// Removes everything flockswitch created outside its own program file: the login
/// item and the settings folder (config, remembered devices, log). The trigger
/// button is already back to normal because the engine releases it when it stops.
pub fn uninstall() {
    if let Some(al) = tray::autostart() {
        if al.is_enabled().unwrap_or(false) {
            if let Err(e) = al.disable() {
                log::warn!("could not remove start at login: {e}");
            }
        }
    }
    if let Some(dir) = Config::path().parent() {
        // The log file may still be open (Windows refuses to delete it); remove what we can.
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let _ = std::fs::remove_dir(dir);
        // Windows keeps our own open log file until we exit; finish the job afterwards.
        if dir.exists() {
            use std::os::windows::process::CommandExt;
            // raw_arg: cmd.exe does not understand Rust's \" escaping of inner quotes.
            let script = format!("/C ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display());
            let _ = update::hidden("cmd").raw_arg(script).spawn();
        }
    }
    log::info!("uninstalled settings and start-at-login");
}

pub fn log_path() -> PathBuf {
    Config::path().with_file_name("flockswitch.log")
}

/// The tray app has no terminal, so it logs to a file next to the config.
fn init_logging(file: Option<PathBuf>) {
    let mut builder = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    builder.format_timestamp_secs();
    if let Some(path) = file {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Start a fresh log each launch so it never grows without bound; a settings
        // window relaunched with OpenGL keeps the first attempt's lines.
        let append = std::env::var(settings_ui::RENDERER_ENV).is_ok();
        let file = std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(&path);
        if let Ok(file) = file {
            builder.target(env_logger::Target::Pipe(Box::new(file)));
        }
    }
    builder.init();
}

/// Lets `flockswitch.exe list` etc. print to the PowerShell/cmd window it was typed in,
/// even though the program is built as a windowed (no console) app.
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
