#![windows_subsystem = "windows"]
mod corsair;
mod inventory;
mod msi;
mod slipstream;
mod smbus;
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
async fn devices_changed(state: tauri::State<'_, Mutex<Controllers>>) -> Result<bool, String> {
    let topology = hid_topology()?;
    let mut controllers = state.lock().unwrap();
    if topology != controllers.topology {
        return Ok(true);
    }
    if controllers
        .last_wireless_check
        .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
    {
        controllers.last_wireless_check = Some(Instant::now());
        return Ok(controllers.usb.receiver.iter().any(|r| r.changed()));
    }
    Ok(false)
}

#[tauri::command]
async fn scan(state: tauri::State<'_, Mutex<Controllers>>) -> Result<Scan, String> {
    let _com = Apartment::init()?;
    Ok(state.lock().unwrap().discover())
}

#[tauri::command]
async fn frame(
    frame: Frame,
    state: tauri::State<'_, Mutex<Controllers>>,
) -> Result<Failures, String> {
    if frame.values().any(|v| v.is_empty() || v.len() > 512) {
        return Err("Paleta inválida".into());
    }
    // Automated UI tests exercise discovery but never drive physical LEDs.
    if cfg!(debug_assertions) && std::env::args().any(|s| s == "--autoteste") {
        return Ok(Failures::new());
    }
    let _com = Apartment::init()?;
    let mut controllers = state.lock().unwrap();
    let mut failures = Failures::new();
    controllers.usb.apply(&frame, &mut failures);
    if let Some(internal) = &mut controllers.internal {
        internal.apply(&frame, &mut failures)
    }
    if let Some(gpu) = &mut controllers.gpu {
        gpu.apply(&frame, &mut failures)
    }
    for (name, lamp) in &controllers.lamps {
        if let Some(colors) = frame.get(name) {
            if let Err(error) = apply_lamp(lamp, colors) {
                failures.insert(name.clone(), error);
            }
        }
    }
    Ok(failures)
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

fn toggle(input: bool) -> Result<bool, String> {
    let _com = Apartment::init()?;
    let audio = volume(input).map_err(|e| e.to_string())?;
    unsafe {
        let muted = !audio.GetMute().map_err(|e| e.to_string())?.as_bool();
        audio
            .SetMute(muted, std::ptr::null())
            .map_err(|e| e.to_string())?;
        Ok(muted)
    }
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
fn smoke_result(result: String, app: tauri::AppHandle) {
    if cfg!(debug_assertions) && std::env::args().any(|s| s == "--autoteste") {
        std::fs::write("autoteste.log", &result).unwrap();
        app.exit(if result.starts_with("OK ") { 0 } else { 1 });
    }
}

fn main() {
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
    let keys = Keys::default();
    tauri::Builder::default()
        .on_page_load(|webview, payload| {
            if cfg!(debug_assertions)
                && std::env::args().any(|s| s == "--autoteste")
                && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
            {
                let _ = webview.eval(include_str!("../tools/smoke.js"));
            }
        })
        .on_window_event(|window, event| {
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
        .manage(keys.clone())
        .setup(move |app| {
            let window = app.get_webview_window("main").unwrap();
            std::thread::spawn(move || {
                let mut down = [false; 4];
                loop {
                    let bindings = *keys.lock().unwrap();
                    for (i, key) in bindings.into_iter().enumerate() {
                        let pressed = key != 0 && unsafe { GetAsyncKeyState(111 + key as i32) } < 0;
                        if pressed && !down[i] {
                            let _ = window.eval(&format!("window.freeRGBShortcut?.({i})"));
                        }
                        down[i] = pressed;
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
            scan,
            devices_changed,
            frame,
            shortcuts,
            mic,
            sound,
            smoke_result
        ])
        .run(tauri::generate_context!())
        .expect("Erro ao iniciar FreeRGB");
}
