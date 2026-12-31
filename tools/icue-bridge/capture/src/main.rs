#![windows_subsystem = "windows"]
//! G-key companion; native NXP routing and model-specific Bragi input.
#[allow(dead_code)]
#[path = "../../../../src/stream_deck.rs"]
mod stream_deck;
mod models;
use models::{Model, Protocol};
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
// Standard Windows keys provide a device-independent fallback. A keyboard,
// mouse or keypad can expose F13..F18 without a vendor-specific HID protocol.
// Read only: never synthesize input or capture ordinary typing.
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}
fn generic_mask() -> u8 {
    (0..6).fold(0, |mask, i| {
        mask | (((unsafe { GetAsyncKeyState(0x7c + i) } as u16 >> 15) as u8) << i)
    })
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
    model: &'static Model,
    input: HidDevice,
    control: HidDevice,
    restore_mode: Option<u16>,
    mask: u8,
    last_route: Instant,
}
impl Drop for Capture {
    fn drop(&mut self) {
        stream_deck::publish(false, 0);
        if self.model.protocol == Protocol::Nxp {
            let _ = route(&self.control, false);
        }
        if let Some(mode) = self.restore_mode {
            let result = self.set_mode(mode);
            if let Err(e) = result { log(&format!("ERRO restaurando modo {}: {e}", self.model.name)); }
        }
        log(&format!("{}: captura encerrada", self.model.name));
    }
}
impl Capture {
    fn bragi_exchange(&self, command: u8, property: u8, value: u16) -> Result<u16, String> {
        let packet = self.model.bragi_command(command, property, value);
        let n = self.control.write(&packet).map_err(|e| e.to_string())?;
        if n != packet.len() { return Err(format!("Comando Bragi incompleto: {n}")); }
        let deadline = Instant::now();
        let mut response = vec![0; self.model.packet_size + 1];
        while deadline.elapsed() < Duration::from_millis(800) {
            let n = self.control.read_timeout(&mut response, 50).map_err(|e| e.to_string())?;
            if let Some(result) = self.model.bragi_response(command, &response[..n]) { return result; }
        }
        Err("Tempo esgotado esperando resposta Bragi".into())
    }
    fn set_mode(&self, mode: u16) -> Result<(), String> {
        match self.model.protocol {
            Protocol::Bragi => self.bragi_exchange(1, 3, mode).map(|_| ()),
            Protocol::Nxp => {
                let mut packet = [0; 65]; packet[1..4].copy_from_slice(&[7, 4, mode as u8]);
                for _ in 0..if mode == 1 { 2 } else { 1 } {
                    if self.control.write(&packet).map_err(|e| e.to_string())? != packet.len() {
                        return Err("Comando NXP incompleto".into());
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
                Ok(())
            }
        }
    }
    fn open() -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let controls: Vec<_> = api
            .device_list()
            .filter(|d| {
                models::find(d.vendor_id(), d.product_id())
                    .is_some_and(|m| m.control() == (d.usage_page(), d.usage()))
            })
            .collect();
        if controls.len() != 1 {
            return Err(format!(
                "Esperado um teclado G-key compativel; encontrados {}",
                controls.len()
            ));
        }
        let c = controls[0];
        let model = models::find(c.vendor_id(), c.product_id()).unwrap();
        let inputs: Vec<_> = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == c.vendor_id()
                    && d.product_id() == c.product_id()
                    && model.input() == (d.usage_page(), d.usage())
                    && d.serial_number() == c.serial_number()
            })
            .collect();
        if inputs.len() != 1 {
            return Err(format!(
                "Esperada uma entrada G-key inequivoca; encontradas {}",
                inputs.len()
            ));
        }
        let input = inputs[0]
            .open_device(&api)
            .map_err(|e| format!("Entrada {}: {e}", model.name))?;
        let control = c
            .open_device(&api)
            .map_err(|e| format!("Controle {}: {e}", model.name))?;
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
        let mut capture = Self {
            model,
            input,
            control,
            restore_mode: None,
            mask: 0,
            last_route: Instant::now(),
        };
        if model.protocol == Protocol::Bragi {
            let mode = capture.bragi_exchange(2, 3, 0)?;
            let experimental = std::env::args().any(|a| a == "--experimental-software-mode");
            if let Some(previous) = model.restore_mode(mode, experimental)? {
                // Set the rollback before writing, including timeout/error paths.
                capture.restore_mode = Some(previous);
                capture.set_mode(2)?;
                if capture.bragi_exchange(2, 3, 0)? != 2 { return Err("Modo Bragi nao confirmado".into()); }
                log(&format!("{}: modo software temporario; pode alterar iluminacao de hardware", model.name));
            }
        } else {
            // The active FreeRGB owns mode on the user's Platinum. K55 has no
            // RGB driver here, so it needs its own temporary software session.
            if model.pid != 0x1b2d {
                capture.restore_mode = Some(1);
                capture.set_mode(2)?;
            }
            route(&capture.control, true)?;
        }
        stream_deck::publish(true, 0);
        log(&format!("{} conectado; G1-G6 nativas; protocolo {:?}", model.name, model.protocol));
        Ok(capture)
    }
    fn tick(&mut self) -> Result<(), String> {
        let mut report = [0; 128];
        let n = self
            .input
            .read_timeout(&mut report, 10)
            .map_err(|e| e.to_string())?;
        if let Some(mask) = self.model.mask(&report[..n]) {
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
        }
        stream_deck::publish(true, self.mask | generic_mask());
        // The normal FreeRGB may rediscover/reinitialize the keyboard. Refresh only
        // these six volatile routes, never change software mode, RGB or thermal state.
        if self.last_route.elapsed() >= Duration::from_secs(2) {
            match self.model.protocol {
                Protocol::Nxp => route(&self.control, true)?,
                // Read mode as a keepalive without taking over RGB resources.
                Protocol::Bragi => {
                    if self.bragi_exchange(2, 3, 0)? != 2 { return Err("Modo software Bragi perdido".into()); }
                }
            }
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
                    log(&format!("Aguardando teclado G-key: {e}"));
                    log("Modo generico automatico: F13-F18 encaminhadas como G1-G6");
                    previous_error = e
                }
                // Keep standard-key input responsive while periodically retrying
                // native discovery, including after USB disconnect/reconnect.
                let retry = Instant::now();
                while !stop.exists() && retry.elapsed() < Duration::from_secs(1) {
                    stream_deck::publish(true, generic_mask());
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
    let _ = std::fs::remove_file(stop);
    log("ponte fisica finalizada");
}
