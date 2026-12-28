#![windows_subsystem = "windows"]
//! Companion for an already-running FreeRGB: edits only the six G-key routes.
#[allow(dead_code)]
#[path = "../../../../src/stream_deck.rs"]
mod stream_deck;
use hidapi::{HidApi, HidDevice};
use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};
fn log(message: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root().join("freergb-keys.log"))
    {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let _ = writeln!(f, "{stamp} {message}");
    }
}
fn root() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}
fn route(device: &HidDevice, enabled: bool) -> Result<(), String> {
    for packet in stream_deck::gkey_routing(enabled) {
        let n = device.write(&packet).map_err(|e| e.to_string())?;
        if n != packet.len() {
            return Err(format!("Roteamento incompleto: {n}"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
struct Capture {
    input: HidDevice,
    control: HidDevice,
    mask: u8,
    last_route: Instant,
}
impl Drop for Capture {
    fn drop(&mut self) {
        stream_deck::publish(false, 0);
        let _ = route(&self.control, false);
        log("captura encerrada; seis rotas restauradas");
    }
}
impl Capture {
    fn open() -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let controls: Vec<_> = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == 0x1b1c
                    && d.product_id() == 0x1b2d
                    && d.usage_page() == 0xffc2
                    && d.usage() == 4
            })
            .collect();
        if controls.len() != 1 {
            return Err(format!(
                "Esperado um K95 Platinum FFC2:4; encontrados {}",
                controls.len()
            ));
        }
        let c = controls[0];
        let inputs: Vec<_> = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == 0x1b1c
                    && d.product_id() == 0x1b2d
                    && d.usage_page() == 0xffc0
                    && d.usage() == 2
                    && d.serial_number() == c.serial_number()
            })
            .collect();
        if inputs.len() != 1 {
            return Err(format!(
                "Esperada uma entrada K95 FFC0:2; encontradas {}",
                inputs.len()
            ));
        }
        let input = inputs[0]
            .open_device(&api)
            .map_err(|e| format!("Entrada K95: {e}"))?;
        let control = c
            .open_device(&api)
            .map_err(|e| format!("Controle K95: {e}"))?;
        let mut stale = [0; 128];
        for _ in 0..256 {
            if input
                .read_timeout(&mut stale, 0)
                .map_err(|e| e.to_string())?
                == 0
            {
                break;
            }
        }
        route(&control, true)?;
        stream_deck::publish(true, 0);
        log("K95 fisico conectado; G1-G6 capturadas; RGB e resfriamento mantidos no FreeRGB");
        Ok(Self {
            input,
            control,
            mask: 0,
            last_route: Instant::now(),
        })
    }
    fn tick(&mut self) -> Result<(), String> {
        let mut report = [0; 128];
        let n = self
            .input
            .read_timeout(&mut report, 50)
            .map_err(|e| e.to_string())?;
        if let Some(mask) = stream_deck::mask(&report[..n]) {
            if mask != self.mask {
                for i in 0..6 {
                    if (mask ^ self.mask) & (1 << i) != 0 {
                        log(&format!(
                            "G{} {}",
                            i + 1,
                            if mask & (1 << i) != 0 { "down" } else { "up" }
                        ));
                    }
                }
            }
            self.mask = mask;
            stream_deck::publish(true, mask);
        }
        // The normal FreeRGB may rediscover/reinitialize the keyboard. Refresh only
        // these six volatile routes, never change software mode, RGB or thermal state.
        if self.last_route.elapsed() >= Duration::from_secs(2) {
            route(&self.control, true)?;
            self.last_route = Instant::now();
        }
        Ok(())
    }
}
fn main() {
    let stop = root().join("freergb-keys.stop");
    let _ = std::fs::remove_file(&stop);
    let _bridge = match stream_deck::start(false) {
        Ok(b) => b,
        Err(e) => {
            log(&format!("ERRO: {e}"));
            return;
        }
    };
    log("ponte fisica iniciada");
    let mut previous_error = String::new();
    while !stop.exists() {
        match Capture::open() {
            Ok(mut capture) => {
                previous_error.clear();
                while !stop.exists() {
                    if let Err(e) = capture.tick() {
                        log(&format!("Desconectado: {e}"));
                        break;
                    }
                }
            }
            Err(e) => {
                if e != previous_error {
                    log(&format!("Aguardando K95: {e}"));
                    previous_error = e
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
    let _ = std::fs::remove_file(stop);
    log("ponte fisica finalizada");
}
