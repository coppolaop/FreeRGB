#![windows_subsystem = "windows"]
mod cooling;
mod updater;
mod button_devices;
mod standard_buttons;
mod corsair;
mod inventory;
mod keyboard_control;
mod headset_button;
mod microphone;
mod msi;
mod pawn;
mod profile_buttons;
mod stream_deck;
mod shortcut_input;
mod slipstream;
mod hid_exchange;
mod smbus;
mod thermal_board;
mod thermal_gpu;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::Manager;
use windows::{
    Devices::{Enumeration::DeviceInformation, Lights::LampArray},
    Win32::{
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::*,
        UI::Input::KeyboardAndMouse::GetAsyncKeyState,
    },
    UI::Color,
};

type Frame = HashMap<String, Vec<[u8; 3]>>;
type Failures = HashMap<String, String>;
type Keys = Arc<Mutex<[u8; 4]>>;

#[tauri::command]
async fn update_check(app: tauri::AppHandle) -> Result<Option<updater::Update>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") { return Ok(None); }
        let state = app.state::<updater::State>();
        if state.busy.load(std::sync::atomic::Ordering::Acquire) { return Ok(state.available.lock().unwrap().clone()); }
        let update = updater::check()?;
        *state.available.lock().unwrap() = update.clone();
        Ok(update)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn update_install(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") { return Err("Atualização bloqueada no autoteste".into()); }
        let state = app.state::<updater::State>();
        if state.busy.swap(true, std::sync::atomic::Ordering::AcqRel) { return Err("Atualização já em andamento".into()); }
        let _busy = updater::Busy(&state.busy);
        let update = state.available.lock().unwrap().clone().ok_or("Nenhuma atualização disponível")?;
        let stage = updater::stage(&update)?;
        // Keep thermal/controller locks until exit so workers cannot restart hardware control.
        let controllers_state = app.state::<Mutex<Controllers>>();
        let engine_state = app.state::<Mutex<cooling::Cooling>>();
        let mut controllers = controllers_state.lock().unwrap();
        let mut engine = engine_state.lock().unwrap();
        if let Err(error) = engine.shutdown(&mut controllers.usb) {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(format!("Atualização cancelada: não foi possível restaurar as ventoinhas: {error}"));
        }
        if let Err(error) = updater::launch(&stage) {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(format!("{error} O controle térmico foi encerrado; reative-o no painel de resfriamento."));
        }
        controllers.usb.release();
        app.exit(0);
        Ok(())
    }).await.map_err(|e| e.to_string())?
}
#[derive(Default, serde::Serialize)]
struct Scan {
    targets: Vec<String>,
    inventory: Vec<String>,
    devices: Vec<inventory::Device>,
    #[serde(rename = "retryRequired")]
    retry_required: bool,
}

#[derive(Default)]
struct Controllers {
    topology: Vec<String>,
    last_wireless_check: Option<Instant>,
    internal: Option<smbus::Internal>,
    gpu: Option<msi::Gpu>,
    usb: corsair::Usb,
    lamps: HashMap<String, LampArray>,
}

fn sample(palette: &[[u8; 3]], index: usize, total: usize) -> [u8; 3] {
    palette[index * palette.len() / total]
}

struct Apartment;
impl Apartment {
    fn init() -> Result<Self, String> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(|e| e.to_string())?
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

impl Controllers {
    fn dynamic_lighting(&mut self, result: &mut Scan) -> windows::core::Result<()> {
        let devices =
            DeviceInformation::FindAllAsyncAqsFilter(&LampArray::GetDeviceSelector()?)?.join()?;
        for i in 0..devices.Size()? {
            let item = devices.GetAt(i)?;
            let name = item.Name()?.to_string();
            let key = format!("windows:{}", item.Id()?);
            if let Ok(lamp) = LampArray::FromIdAsync(&item.Id()?)?.join() {
                if lamp.LampCount()? > 0 {
                    self.lamps.insert(key.clone(), lamp);
                    result.targets.push(key.clone());
                    result.devices.push(inventory::Device::windows(key, name));
                    continue;
                }
            }
            result.inventory.push(format!("{name} indisponível"));
        }
        Ok(())
    }
    fn discover(&mut self) -> Scan {
        let topology = hid_topology().unwrap_or_default();
        let mut result = Scan::default();
        self.lamps.clear();
        self.usb.discover(&mut result);
        self.gpu = msi::Gpu::discover(&mut result);
        self.internal = smbus::Internal::discover(&mut result);
        if let Err(err) = self.dynamic_lighting(&mut result) {
            result
                .inventory
                .push(format!("Iluminação Dinâmica indisponível: {err}"));
        }
        result.devices.extend(inventory::describe(&result.targets));
        self.topology = topology;
        self.last_wireless_check = Some(Instant::now());
        result
    }
}

fn hid_topology() -> Result<Vec<String>, String> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let mut paths: Vec<_> = api
        .device_list()
        .map(|d| d.path().to_string_lossy().into_owned())
        .collect();
    paths.sort();
    Ok(paths)
}

#[tauri::command]
async fn devices_changed(app: tauri::AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        let topology = hid_topology()?;
        let mut controllers = state.lock().unwrap();
        if topology != controllers.topology {
            return Ok(true);
        }
        if controllers
            .last_wireless_check
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(5))
        {
            controllers.last_wireless_check = Some(Instant::now());
            return Ok(controllers.usb.receiver.iter().any(|r| r.changed()));
        }
        Ok(false)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn scan(app: tauri::AppHandle) -> Result<Scan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        let _com = Apartment::init()?;
        let result = Ok(state.lock().unwrap().discover());
        result
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn frame(
    frame: Frame,
    microphone: Option<microphone::Config>,
    keyboard: Option<keyboard_control::Colors>,
    app: tauri::AppHandle,
) -> Result<Failures, String> {
    if frame.values().any(|v| v.is_empty() || v.len() > 512) {
        return Err("Paleta inválida".into());
    }
    // Automated UI tests exercise discovery but never drive physical LEDs.
    if cfg!(debug_assertions) && std::env::args().any(|s| s == "--autoteste") {
        return Ok(Failures::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        let _com = Apartment::init()?;
        let mut controllers = state.lock().unwrap();
        controllers.usb.microphone.config = microphone.unwrap_or_default();
        controllers.usb.keyboard_colors = keyboard.unwrap_or_default();
        let mut failures = Failures::new();
        // Stage the slow GPU writes before any device displays this frame.
        if let Some(gpu) = &mut controllers.gpu {
            gpu.prepare(&frame, &mut failures);
            gpu.commit(&mut failures);
        }
        // Other transports can run during the GPU's final settling interval.
        controllers.usb.apply(&frame, &mut failures);
        if let Some(internal) = &mut controllers.internal {
            internal.apply(&frame, &mut failures)
        }
        for (name, lamp) in &controllers.lamps {
            if let Some(colors) = frame.get(name) {
                if let Err(error) = apply_lamp(lamp, colors) {
                    failures.insert(name.clone(), error);
                }
            }
        }
        if let Some(gpu) = &mut controllers.gpu {
            gpu.wait_ready();
        }
        Ok(failures)
    }).await.map_err(|e| e.to_string())?
}

fn apply_lamp(lamp: &LampArray, colors: &[[u8; 3]]) -> Result<(), String> {
    if !lamp.IsAvailable().map_err(|e| e.to_string())? {
        return Err("O Windows não concedeu o controle desta saída.".into());
    }
    let n = lamp.LampCount().map_err(|e| e.to_string())?;
    let indices: Vec<_> = (0..n).collect();
    let values: Vec<_> = indices
        .iter()
        .map(|&index| {
            let [r, g, b] = sample(colors, index as usize, n as usize);
            Color {
                A: 255,
                R: r,
                G: g,
                B: b,
            }
        })
        .collect();
    lamp.SetColorsForIndices(&values, &indices)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn volume(input: bool) -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoint = enumerator
            .GetDefaultAudioEndpoint(if input { eCapture } else { eRender }, eMultimedia)?;
        endpoint.Activate(CLSCTX_ALL, None)
    }
}

#[tauri::command]
async fn microphone_status(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    // Synchronous Tauri commands run on the UI thread. Polling must neither
    // block that thread nor accumulate waiters behind a slow hardware frame.
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        let controllers = state.try_lock().map_err(|_| "Atualização de hardware em andamento".to_string())?;
        let usb = &controllers.usb;
        let mut status = usb.microphone.status();
        status["transportError"] = serde_json::json!(usb.microphone_error);
        status["buttonError"] = serde_json::json!(usb.headset_button_error);
        Ok(status)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn keyboard_status(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        let result = Ok(state.try_lock().map_err(|_| "Atualização de hardware em andamento".to_string())?.usb.keyboard_status());
        result
    }).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn keyboard_lock_set(locked: bool, source: Option<String>, app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") {
            return Err("Alterações de teclado bloqueadas no autoteste".into());
        }
        let mut controllers = state.lock().unwrap();
        if source.as_deref().is_some_and(|source| source != controllers.usb.keyboard_source()) {
            return Err("O teclado de origem mudou; atualize a lista".into());
        }
        controllers.usb.set_windows_locked(locked)?;
        Ok(controllers.usb.keyboard_status())
    }).await.map_err(|e| e.to_string())?
}

fn toggle(input: bool) -> Result<bool, String> {
    if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") {
        return Err("Alterações de áudio bloqueadas no autoteste".into());
    }
    let _com = Apartment::init()?;
    let audio = volume(input).map_err(|e| e.to_string())?;
    unsafe {
        let muted = !audio.GetMute().map_err(|e| e.to_string())?.as_bool();
        set_audio_mute(&audio, muted)?;
        Ok(muted)
    }
}

fn set_audio_mute(audio: &IAudioEndpointVolume, muted: bool) -> Result<(), String> {
    if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") {
        return Err("Alterações de áudio bloqueadas no autoteste".into());
    }
    unsafe { audio.SetMute(muted, std::ptr::null()) }.map_err(|e| e.to_string())
}

fn headset_button_action(press: headset_button::Press) -> Result<(), String> {
    let _com = Apartment::init()?;
    let (source, audio) = microphone::identified_endpoint().map_err(|e| e.to_string())?;
    let current = unsafe { audio.GetMute() }.map_err(|e| e.to_string())?.as_bool();
    if let Some(desired) = press.desired(Instant::now(), &source, current) {
        // The opaque, consumed Press authorizes this one write. It cannot be
        // constructed by an LED refresh, a mouse click or a capture event.
        set_audio_mute(&audio, desired)?;
    }
    Ok(())
}
#[tauri::command]
async fn mic() -> Result<bool, String> {
    toggle(true)
}
#[tauri::command]
async fn sound() -> Result<bool, String> {
    toggle(false)
}

#[tauri::command]
fn shortcuts(keys: [u8; 4], state: tauri::State<'_, Keys>) -> Result<(), String> {
    if keys.iter().any(|&k| k > 12) {
        return Err("Tecla inválida".into());
    }
    *state.lock().unwrap() = keys;
    Ok(())
}

#[tauri::command]
async fn profile_button_status(app: tauri::AppHandle) -> Result<Vec<serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Controllers>>();
        let result = Ok(state.try_lock().map_err(|_| "Atualização de hardware em andamento".to_string())?.usb.profile_button_status());
        result
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn standard_button_status(state: tauri::State<'_, standard_buttons::Shared>) -> serde_json::Value {
    state.lock().unwrap().status()
}
#[tauri::command]
fn standard_button_bindings(bindings: Vec<standard_buttons::Binding>, state: tauri::State<'_, standard_buttons::Shared>) -> Result<u64, String> {
    state.lock().unwrap().configure(bindings)
}
#[tauri::command]
fn standard_button_take(id: u64, state: tauri::State<'_, standard_buttons::Shared>) -> Option<standard_buttons::Binding> {
    state.lock().unwrap().take(id, Instant::now())
}

#[tauri::command]
fn smoke_result(result: String, app: tauri::AppHandle) {
    if cfg!(debug_assertions) && std::env::args().any(|s| s == "--autoteste") {
        std::fs::write("autoteste.log", &result).unwrap();
        app.exit(if result.starts_with("OK ") { 0 } else { 1 });
    }
}

#[tauri::command]
async fn cooling_status(app: tauri::AppHandle) -> Result<cooling::Snapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<cooling::Cooling>>();
        let result = Ok(state.try_lock().map_err(|_| "Atualização de hardware em andamento".to_string())?.snapshot.clone());
        result
    }).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cooling_config(
    config: cooling::Config,
    app: tauri::AppHandle,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<cooling::Cooling>>();
        if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") {
            return Err("Escritas térmicas bloqueadas no autoteste".into());
        }
        let result = state.lock().unwrap().configure(config);
        result
    }).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cooling_test(
    channel: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<cooling::Cooling>>();
        if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") {
            return Err("Testes físicos bloqueados no autoteste".into());
        }
        let result = state.lock().unwrap().test(channel);
        result
    }).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cooling_stop(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<cooling::Cooling>>();
        state.lock().unwrap().cancel();
        Ok(())
    }).await.map_err(|e| e.to_string())?
}
fn hidden_command(name: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new(name);
    command.creation_flags(0x08000000);
    command
}
// One UI/thermal owner per machine. The supervisor has its own explicit mode.
fn single_instance() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attr: *const std::ffi::c_void, owner: i32, name: *const u16) -> usize;
        fn GetLastError() -> u32;
        fn FindWindowW(class: *const u16, title: *const u16) -> usize;
        fn ShowWindow(window: usize, command: i32) -> i32;
        fn SetForegroundWindow(window: usize) -> i32;
    }
    let name: Vec<_> = "Global\\FreeRGB.NativeControl\0".encode_utf16().collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let existing = handle != 0 && unsafe { GetLastError() } == 183;
    if existing && !std::env::args().any(|a| a == "--tray") {
        let title: Vec<_> = "FreeRGB\0".encode_utf16().collect();
        unsafe {
            let window = FindWindowW(std::ptr::null(), title.as_ptr());
            if window != 0 {
                ShowWindow(window, 9);
                SetForegroundWindow(window);
            }
        }
    }
    handle != 0 && !existing
}
#[tauri::command]
fn startup_status() -> bool {
    hidden_command("schtasks.exe")
        .args(["/Query", "/TN", "FreeRGB"])
        .output()
        .is_ok_and(|r| r.status.success())
}
#[tauri::command]
fn startup_set(enabled: bool) -> Result<(), String> {
    if cfg!(debug_assertions) && std::env::args().any(|a| a == "--autoteste") {
        return Err("Inicialização bloqueada no autoteste".into());
    }
    if !enabled {
        if !startup_status() {
            return Ok(());
        }
        let result = hidden_command("schtasks.exe")
            .args(["/Delete", "/TN", "FreeRGB", "/F"])
            .output()
            .map_err(|e| e.to_string())?;
        return if result.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&result.stderr).into_owned())
        };
    }
    let result = hidden_command("whoami.exe")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .map_err(|e| e.to_string())?;
    let line = String::from_utf8_lossy(&result.stdout);
    let sid = line
        .trim()
        .split(',')
        .nth(1)
        .unwrap_or("")
        .trim_matches('"');
    if !sid.starts_with("S-1-")
        || !sid
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-' || b == b'S')
    {
        return Err("Não foi possível identificar a conta do Windows".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let escaped = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    std::fs::create_dir_all(cooling::directory()).map_err(|e| e.to_string())?;
    let path = cooling::directory().join("startup.xml");
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers><Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><RestartOnFailure><Interval>PT1M</Interval><Count>3</Count></RestartOnFailure></Settings><Actions Context="Author"><Exec><Command>{escaped}</Command><Arguments>--tray</Arguments></Exec></Actions></Task>"#
    );
    let bytes: Vec<u8> = std::iter::once(0xfeffu16)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let result = hidden_command("schtasks.exe")
        .args(["/Create", "/TN", "FreeRGB", "/XML"])
        .arg(&path)
        .arg("/F")
        .output()
        .map_err(|e| e.to_string())?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Inicialização não registrada: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        ))
    }
}

fn main() {
    let arguments: Vec<_> = std::env::args().collect();
    if arguments.iter().any(|a| a == "--stream-deck-simulate") {
        match stream_deck::start(true) {
            Ok(_bridge) => loop { std::thread::sleep(Duration::from_secs(1)); },
            Err(error) => { let _ = std::fs::write("stream-deck-error.log", error); }
        }
        return;
    }
    if arguments.iter().any(|a| a == "--standard-buttons-diagnostics") {
        let result = standard_buttons::diagnostics();
        let _ = std::fs::write("target/standard-buttons-diagnostics.json", serde_json::to_vec_pretty(&result).unwrap());
        return;
    }
    if arguments.iter().any(|a| a == "--microphone-input-trace") {
        if let Err(error) = microphone::input_trace() {
            let _ = std::fs::write("target/microphone-input-trace-error.txt", error);
        }
        return;
    }
    if arguments.iter().any(|a| a == "--microphone-diagnostics") {
        let result = microphone::diagnostics();
        let _ = std::fs::write("microphone-diagnostics.json", serde_json::to_vec_pretty(&result).unwrap());
        return;
    }
    if arguments
        .iter()
        .any(|a| a == "--profile-buttons-diagnostics")
    {
        let result = profile_buttons::diagnostics();
        let _ = std::fs::write(
            "profile-buttons-diagnostics.json",
            serde_json::to_vec_pretty(&result).unwrap(),
        );
        return;
    }
    if cfg!(debug_assertions) && arguments.iter().any(|a| a == "--guard-selftest") {
        let result = cooling::guard_selftest();
        std::fs::write(
            "guard-selftest.json",
            serde_json::to_vec_pretty(&result).unwrap(),
        )
        .unwrap();
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if cfg!(debug_assertions) {
        if let Some(index) = arguments.iter().position(|a| a == "--guard-parent") {
            let seconds = arguments
                .get(index + 1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(1)
                .min(35);
            std::thread::sleep(Duration::from_secs(seconds));
            return;
        }
    }
    if let Some(index) = arguments.iter().position(|a| a == "--cooling-guard") {
        if let Some(parent) = arguments.get(index + 1).and_then(|p| p.parse().ok()) {
            cooling::guard_main(parent);
        }
        return;
    }
    if arguments.iter().any(|a| a == "--install-startup") {
        let result = startup_set(true);
        let _ = std::fs::write(
            "startup-result.json",
            serde_json::to_string(&result).unwrap(),
        );
        return;
    }
    if arguments.iter().any(|a| a == "--thermal-diagnostics") {
        let mut controllers = Controllers::default();
        let _ = controllers.discover();
        let mut engine = cooling::Cooling::new();
        engine.read_only();
        engine.tick(&mut controllers.usb);
        std::fs::write(
            "thermal-diagnostics.json",
            serde_json::to_vec_pretty(&engine.snapshot).unwrap(),
        )
        .unwrap();
        return;
    }
    if std::env::args().any(|arg| arg == "--diagnostico") {
        let _com = Apartment::init().unwrap();
        let mut report = Controllers::default().discover();
        for (input, name) in [(true, "Microfone"), (false, "Saída")] {
            report
                .inventory
                .push(format!("{name} acessível: {}", volume(input).is_ok()));
        }
        std::fs::write(
            "diagnostico.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        return;
    }
    if !arguments.iter().any(|a| a == "--autoteste") && !single_instance() {
        return;
    }
    let _stream_deck = if arguments.iter().any(|a| a == "--stream-deck") {
        match stream_deck::start(false) {
            Ok(bridge) => Some(bridge),
            Err(error) => { let _ = std::fs::write("stream-deck-error.log", error); None }
        }
    } else { None };
    let keys = Keys::default();
    tauri::Builder::default()
        .on_page_load(|webview, payload| {
            if std::env::args().any(|a|a=="--cooling")&&matches!(payload.event(),tauri::webview::PageLoadEvent::Finished){let _=webview.eval("go(5)");}
            if std::env::args().any(|a|a=="--profile-buttons-validation")&&matches!(payload.event(),tauri::webview::PageLoadEvent::Finished){let _=webview.eval("go(3)");}
            if cfg!(debug_assertions)
                && std::env::args().any(|s| s == "--autoteste")
                && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
            {
                let _ = webview.eval(include_str!("../tools/smoke.js"));
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested{api,..}=event{
                api.prevent_close();let _=window.hide();
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window
                    .state::<Mutex<Controllers>>()
                    .lock()
                    .unwrap()
                    .usb
                    .release();
            }
        })
        .manage(Mutex::new(Controllers::default()))
        .manage(updater::State::default())
        .manage(keys.clone())
        .manage(standard_buttons::Shared::default())
        .manage(Mutex::new(cooling::Cooling::new()))
        .setup(move |app| {
            let automated=cfg!(debug_assertions)&&std::env::args().any(|a|a=="--autoteste");
            if !automated{
                use tauri::{menu::{Menu,MenuItem},tray::TrayIconBuilder};
                let open=MenuItem::with_id(app,"open","Abrir FreeRGB",true,None::<&str>)?;
                let exit=MenuItem::with_id(app,"quit","Sair e restaurar ventoinhas",true,None::<&str>)?;
                let menu=Menu::with_items(app,&[&open,&exit])?;
                TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("FreeRGB · iluminação e refrigeração").menu(&menu).show_menu_on_left_click(true).on_menu_event(|app,event|{
                    if event.id.as_ref()=="open"{if let Some(window)=app.get_webview_window("main"){let _=window.show();let _=window.set_focus();}}
                    if event.id.as_ref()=="quit"{let result={let controllers_state=app.state::<Mutex<Controllers>>();let engine_state=app.state::<Mutex<cooling::Cooling>>();let mut controllers=controllers_state.lock().unwrap();let mut engine=engine_state.lock().unwrap();let result=engine.shutdown(&mut controllers.usb);if result.is_ok(){controllers.usb.release();}result};if result.is_ok(){app.exit(0);}else if let Some(window)=app.get_webview_window("main"){let _=window.show();let _=window.eval("alert('Não foi possível restaurar as ventoinhas. Consulte o painel de resfriamento antes de sair.')");}}
                }).build(app)?;
                if std::env::args().any(|a|a=="--tray"){if let Some(window)=app.get_webview_window("main"){let _=window.hide();}}
                let handle=app.handle().clone();
                std::thread::spawn(move||{
                    // The worker owns thermal state; the window can remain hidden.
                    let mut initialized=false;
                    loop{
                        {let controller_state=handle.state::<Mutex<Controllers>>();let engine_state=handle.state::<Mutex<cooling::Cooling>>();let mut controllers=controller_state.lock().unwrap();let mut engine=engine_state.lock().unwrap();
                         if !initialized{controllers.usb.discover(&mut Scan::default());engine.startup_recovery(&mut controllers.usb);initialized=true;}
                         engine.tick(&mut controllers.usb);
                        }
                        std::thread::sleep(Duration::from_secs(2));
                    }
                });
            }
            let window = app.get_webview_window("main").unwrap();
            if !automated {
                let input_window = window.clone();
                standard_buttons::start(app.state::<standard_buttons::Shared>().inner().clone(), move |event| {
                    let _ = input_window.eval(&format!("window.freeRGBStandardButton?.({event})"));
                });
                let handle = app.handle().clone();
                let input_window = window.clone();
                std::thread::spawn(move || {
                  let trace = std::env::args().any(|a| a == "--profile-buttons-validation");
                  let mut last_trace = Instant::now();
                  loop {
                    let controller_state = handle.state::<Mutex<Controllers>>();
                    let (events, brightness, keyboard_source, presses, status) = if let Ok(mut controllers) = controller_state.try_lock() {
                        controllers.usb.maintain_lighting();
                        let events = controllers.usb.poll_profile_buttons();
                        let brightness = controllers.usb.take_brightness_presses();
                        let presses = controllers.usb.poll_headset_buttons();
                        controllers.usb.poll_microphone();
                        let status = (trace && last_trace.elapsed() >= Duration::from_secs(1))
                            .then(|| controllers.usb.profile_button_status());
                        (events, brightness, controllers.usb.keyboard_source(), presses, status)
                    } else { (Vec::new(), 0, "", Vec::new(), None) };
                    // Preserve microphone state if multiple sources produced
                    // conflicting intents. No cached action or retry queue.
                    if presses.len() == 1 {
                        let result = headset_button_action(presses.into_iter().next().unwrap());
                        if let Ok(mut controllers) = controller_state.lock() {
                            controllers.usb.headset_button_error = result.err();
                            controllers.usb.microphone.invalidate();
                            controllers.usb.poll_microphone();
                        }
                    }
                    if let Some(status) = status {
                        // Opt-in diagnostics contain only connection state and
                        // profile-button counts, never typed keys or raw input.
                        let _ = std::fs::write("profile-buttons-validation.json", serde_json::to_vec_pretty(&status).unwrap());
                        last_trace = Instant::now();
                    }
                    // Never hold the controller lock while entering the WebView.
                    for source in events {
                        let source = serde_json::to_string(source).unwrap();
                        let _ = input_window.eval(&format!("window.freeRGBProfileButton?.({source})"));
                    }
                    if brightness > 0 {
                        let source = serde_json::to_string(keyboard_source).unwrap();
                        let _ = input_window.eval(&format!("window.freeRGBKeyboardBrightness?.({brightness},{source})"));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                  }
                });
            }
            std::thread::spawn(move || {
                let mut gate = shortcut_input::Gate::default();
                loop {
                    let bindings = *keys.lock().unwrap();
                    let pressed = bindings.map(|key| key != 0 && unsafe { GetAsyncKeyState(111 + key as i32) } < 0);
                    for i in gate.sample(bindings, pressed) {
                        let key = bindings[i];
                        let _ = window.eval(&format!("window.freeRGBShortcut?.({i},{key})"));
                    }
                    std::thread::sleep(Duration::from_millis(if bindings == [0; 4] {
                        250
                    } else {
                        20
                    }));
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            update_check,
            update_install,
            scan,
            devices_changed,
            frame,
            shortcuts,
            profile_button_status,
            standard_button_status,
            standard_button_bindings,
            standard_button_take,
            microphone_status,
            keyboard_status,
            keyboard_lock_set,
            mic,
            sound,
            smoke_result
            ,cooling_status,cooling_config,cooling_test,cooling_stop,startup_set,startup_status
        ])
        .run(tauri::generate_context!())
        .expect("Erro ao iniciar FreeRGB");
}
