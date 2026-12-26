//! PIIX4 SMBus transport through the signed PawnIO module.
//! No SPD, firmware, voltage or fan speed commands are exposed.
use crate::{Failures, Frame, Scan};
use std::{ffi::c_void, time::Duration};
type Open = unsafe extern "system" fn(*mut usize) -> i32;
type Load = unsafe extern "system" fn(usize, *const u8, usize) -> i32;
type Execute = unsafe extern "system" fn(
    usize,
    *const u8,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type Close = unsafe extern "system" fn(usize) -> i32;
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: usize, flags: u32) -> usize;
    fn GetProcAddress(module: usize, symbol: *const u8) -> *const ();
    fn FreeLibrary(module: usize) -> i32;
    fn CreateMutexW(attr: *const c_void, owner: i32, name: *const u16) -> usize;
    fn WaitForSingleObject(handle: usize, millis: u32) -> u32;
    fn ReleaseMutex(handle: usize) -> i32;
    fn CloseHandle(handle: usize) -> i32;
}
struct Driver {
    dll: usize,
    handle: usize,
    execute: Execute,
    close: Close,
    mutex: usize,
}
impl Drop for Driver {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
            CloseHandle(self.mutex);
            FreeLibrary(self.dll);
        }
    }
}
struct Lock(usize);
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: usize,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}
pub(crate) fn b450_aorus_m() -> bool {
    let sub: Vec<_> = "HARDWARE\\DESCRIPTION\\System\\BIOS\0"
        .encode_utf16()
        .collect();
    let name: Vec<_> = "BaseBoardProduct\0".encode_utf16().collect();
    let mut data = [0u16; 128];
    let mut size = 256;
    let status = unsafe {
        RegGetValueW(
            (-2147483646isize) as usize,
            sub.as_ptr(),
            name.as_ptr(),
            2,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == 0
        && String::from_utf16_lossy(&data[..data.iter().position(|&c| c == 0).unwrap_or(128)])
            == "B450 AORUS M"
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
        }
    }
}
impl Driver {
    fn open() -> Result<Self, String> {
        let mut path = std::env::current_exe().map_err(|e| e.to_string())?;
        path.pop();
        path.push("PawnIOLib.dll");
        if !path.exists() {
            return Err("Biblioteca PawnIOLib.dll ausente ao lado do FreeRGB.exe.".into());
        }
        let wide: Vec<_> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        unsafe {
            let dll = LoadLibraryExW(wide.as_ptr(), 0, 0x100 | 0x800);
            if dll == 0 {
                return Err("Falha ao carregar PawnIOLib.dll".into());
            }
            macro_rules! symbol {
                ($s:literal,$t:ty) => {{
                    let p = GetProcAddress(dll, concat!($s, "\0").as_ptr());
                    if p.is_null() {
                        FreeLibrary(dll);
                        return Err("Biblioteca PawnIO incompatível".into());
                    }
                    std::mem::transmute::<*const (), $t>(p)
                }};
            }
            let open = symbol!("pawnio_open", Open);
            let load = symbol!("pawnio_load", Load);
            let execute = symbol!("pawnio_execute", Execute);
            let close = symbol!("pawnio_close", Close);
            let mut handle = 0;
            let status = open(&mut handle);
            if status < 0 {
                FreeLibrary(dll);
                if status as u32 == 0x80070005 {
                    return Err("Acesso ao PawnIO negado. Feche o FreeRGB e abra como administrador para habilitar RAM e placa-mãe.".into());
                }
                return Err(format!("Instale o driver PawnIO oficial e abra o FreeRGB como administrador. Acesso SMBus {status:08X}."));
            }
            let blob = include_bytes!("../vendor/pawnio/SmbusPIIX4.bin");
            let status = load(handle, blob.as_ptr(), blob.len());
            if status < 0 {
                close(handle);
                FreeLibrary(dll);
                return Err(format!("Módulo AMD SMBus indisponível ({status:08X})."));
            }
            let name: Vec<_> = "Global\\Access_SMBUS.HTP.Method\0".encode_utf16().collect();
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if mutex == 0 {
                close(handle);
                FreeLibrary(dll);
                return Err("Sem acesso ao bloqueio compartilhado SMBus.".into());
            }
            Ok(Self {
                dll,
                handle,
                execute,
                close,
                mutex,
            })
        }
    }
    fn lock(&self) -> Result<Lock, String> {
        match unsafe { WaitForSingleObject(self.mutex, 2000) } {
            0 | 0x80 => Ok(Lock(self.mutex)),
            _ => Err("SMBus ocupado. Feche outros aplicativos de controle de hardware.".into()),
        }
    }
    fn call(&self, name: &[u8], input: &[u64], output: &mut [u64]) -> Result<(), String> {
        let mut count = 0;
        let status = unsafe {
            (self.execute)(
                self.handle,
                name.as_ptr(),
                input.as_ptr(),
                input.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut count,
            )
        };
        if status < 0 {
            return Err(format!("SMBus {status:08X}"));
        }
        if count < output.len() {
            return Err("Resposta SMBus incompleta".into());
        }
        Ok(())
    }
    fn select(&self, port: u8) -> Result<(), String> {
        self.call(b"ioctl_piix4_port_sel\0", &[port as u64], &mut [0])
    }
    fn xfer(&self, addr: u8, reg: u8, value: Option<u8>) -> Result<u8, String> {
        let input = [
            addr as u64,
            u64::from(value.is_none()),
            reg as u64,
            2,
            value.unwrap_or(0) as u64,
            0,
            0,
            0,
            0,
        ];
        let mut out = [0; 5];
        self.call(b"ioctl_smbus_xfer\0", &input, &mut out)?;
        Ok(out[0] as u8)
    }
    fn read(&self, a: u8, r: u8) -> Result<u8, String> {
        self.xfer(a, r, None)
    }
    fn quick(&self, address: u8) -> Result<(), String> {
        self.call(
            b"ioctl_smbus_xfer\0",
            &[address as u64, 0, 0, 0, 0, 0, 0, 0, 0],
            &mut [0; 5],
        )
    }
    fn block(&self, address: u8, reg: u8, bytes: &[u8; 32]) -> Result<(), String> {
        let mut input = [0u64; 9];
        input[..4].copy_from_slice(&[address as u64, 0, reg as u64, 5]);
        let mut packed = [0; 40];
        packed[0] = 32;
        packed[1..33].copy_from_slice(bytes);
        for (dst, part) in input[4..].iter_mut().zip(packed.chunks_exact(8)) {
            *dst = u64::from_le_bytes(part.try_into().unwrap());
        }
        self.call(b"ioctl_smbus_xfer\0", &input, &mut [0; 5])
    }
    fn word(&self, address: u8, reg: u8, value: u16) -> Result<(), String> {
        self.call(
            b"ioctl_smbus_xfer\0",
            &[address as u64, 0, reg as u64, 3, value as u64, 0, 0, 0, 0],
            &mut [0; 5],
        )
    }
    fn write(&self, a: u8, r: u8, v: u8) -> Result<(), String> {
        self.xfer(a, r, Some(v))?;
        Ok(())
    }
}
#[derive(Clone, Copy)]
enum Kind {
    Ram(u8),
    Fusion(u8),
    Fusion2(Option<u8>),
}
struct Target {
    name: String,
    port: u8,
    address: u8,
    kind: Kind,
    last: Option<[u8; 3]>,
}
pub struct Internal {
    driver: Driver,
    targets: Vec<Target>,
    fusion_images: [[[u8; 16]; 10]; 2],
    fusion_dirty: [bool; 2],
}
impl Internal {
    pub fn discover(scan: &mut Scan) -> Option<Self> {
        let result = (|| {
            let driver = Driver::open()?;
            let mut identity = [0; 3];
            driver.call(b"ioctl_identity\0", &[], &mut identity)?;
            // This implementation targets the user's AMD 790B / Gigabyte 1458 board.
            if identity[2] & 0xffff_ffff != 0x790b1022 || (identity[2] >> 32) & 0xffff != 0x1458 {
                return Err(
                    "SMBus disponível, mas a placa não corresponde à B450 Gigabyte prevista."
                        .into(),
                );
            }
            let mut targets = Vec::new();
            {
                let _lock = driver.lock()?;
                for port in 0..=1 {
                    if let Err(e) = driver.select(port) {
                        scan.inventory
                            .push(format!("SMBus {port} indisponível: {e}"));
                        if port == 0 {
                            scan.retry_required = true;
                        }
                        continue;
                    }
                    for address in (0x58..=0x5f).chain(0x18..=0x1f) {
                        let info = match identify_ram(
                            |reg| driver.read(address, reg),
                            |reg, value| driver.write(address, reg, value),
                        ) {
                            Ok(Some(info)) => info,
                            Ok(None) => continue,
                            Err(error) => {
                                scan.inventory.push(format!(
                                    "RAM {address:02X} no barramento {port}: {error}"
                                ));
                                scan.retry_required = true;
                                continue;
                            }
                        };
                        let name = format!("Vengeance RGB Pro · barramento {port} · {address:02X}");
                        scan.inventory.push(format!(
                            "{name} · identidade e CRC confirmados · protocolo {}",
                            info[28]
                        ));
                        targets.push(Target {
                            name,
                            port,
                            address,
                            kind: Kind::Ram(info[28]),
                            last: None,
                        });
                    }
                    if driver.read(0x28, 0xf2) == Ok(0xc4) {
                        for channel in 0..2 {
                            let name = format!(
                                "Gigabyte RGB Fusion · barramento {port} · canal {}",
                                channel + 1
                            );
                            targets.push(Target {
                                name,
                                port,
                                address: 0x28,
                                kind: Kind::Fusion(channel),
                                last: None,
                            });
                        }
                    }
                    if b450_aorus_m() && driver.quick(0x68).is_ok() {
                        let name = format!("B450 AORUS M · RGB + ARGB · barramento {port}");
                        scan.inventory
                            .push(format!("{name} · RGB Fusion 2 presente em 68"));
                        targets.push(Target {
                            name,
                            port,
                            address: 0x68,
                            kind: Kind::Fusion2(None),
                            last: None,
                        });
                        for (zone, label) in
                            [(7, "ARGB 1"), (8, "ARGB 2"), (10, "LEDs da placa e RGB")]
                        {
                            targets.push(Target {
                                name: format!("B450 AORUS M · {label} · barramento {port}"),
                                port,
                                address: 0x68,
                                kind: Kind::Fusion2(Some(zone)),
                                last: None,
                            });
                        }
                    }
                }
            }
            if targets.is_empty() {
                scan.inventory.push("SMBus acessível. Nenhum controlador RAM ou Fusion compatível respondeu. Os conectores ARGB podem usar outro protocolo.".into())
            }
            for t in &targets {
                scan.targets.push(t.name.clone())
            }
            Ok::<_, String>(Self {
                driver,
                targets,
                fusion_images: [[[0; 16]; 10]; 2],
                fusion_dirty: [false; 2],
            })
        })();
        match result {
            Ok(v) => Some(v),
            Err(e) => {
                if (e.starts_with("SMBus ") && !e.starts_with("SMBus disponível, mas a placa"))
                    || e.starts_with("Resposta SMBus incompleta")
                {
                    scan.retry_required = true;
                }
                scan.inventory.push(e);
                None
            }
        }
    }
    pub fn apply(&mut self, frame: &Frame, failures: &mut Failures) {
        for port in 0..=1 {
            let active: Vec<_> = self
                .targets
                .iter()
                .filter(|t| {
                    t.port == port
                        && matches!(t.kind, Kind::Fusion2(_))
                        && frame.contains_key(&t.name)
                })
                .collect();
            if active.is_empty() {
                continue;
            }
            let mut next = self.fusion_images[port as usize];
            for target in &active {
                if let Kind::Fusion2(zone) = target.kind {
                    update_fusion_image(&mut next, zone, frame[&target.name][0]);
                }
            }
            if next == self.fusion_images[port as usize] && !self.fusion_dirty[port as usize] {
                continue;
            }
            let result = (|| {
                let _lock = self.driver.lock()?;
                self.driver.select(port)?;
                for pair in 0..5 {
                    if !self.fusion_dirty[port as usize]
                        && next[pair * 2..pair * 2 + 2]
                            == self.fusion_images[port as usize][pair * 2..pair * 2 + 2]
                    {
                        continue;
                    }
                    let mut packet = [0; 32];
                    packet[..16].copy_from_slice(&next[pair * 2]);
                    packet[16..].copy_from_slice(&next[pair * 2 + 1]);
                    self.driver.block(0x68, 0x20 + 2 * pair as u8, &packet)?;
                }
                self.driver.word(0x68, 0x17, 0x01ff)
            })();
            match result {
                Ok(()) => {
                    self.fusion_images[port as usize] = next;
                    self.fusion_dirty[port as usize] = false;
                }
                Err(e) => {
                    self.fusion_dirty[port as usize] = true;
                    for target in active {
                        failures.insert(target.name.clone(), e.clone());
                    }
                }
            }
        }
        for target in &mut self.targets {
            if matches!(target.kind, Kind::Fusion2(_)) {
                continue;
            }
            let Some(colors) = frame.get(&target.name) else {
                target.last = None;
                continue;
            };
            let rgb = colors[0];
            if target.last == Some(rgb) {
                continue;
            }
            let result = (|| {
                let _lock = self.driver.lock()?;
                self.driver.select(target.port)?;
                match target.kind {
                    Kind::Ram(protocol) => {
                        ram_color(&self.driver, target.address, protocol, colors)
                    }
                    Kind::Fusion(ch) => fusion_color(&self.driver, ch, rgb),
                    Kind::Fusion2(_) => unreachable!(),
                }
            })();
            match result {
                Ok(()) => target.last = Some(rgb),
                Err(e) => {
                    target.last = None;
                    failures.insert(target.name.clone(), e);
                }
            }
        }
    }
}
fn identify_ram(
    mut read: impl FnMut(u8) -> Result<u8, String>,
    mut write: impl FnMut(u8, u8) -> Result<(), String>,
) -> Result<Option<[u8; 32]>, String> {
    let Ok(signature) = read(0x43) else {
        return Ok(None);
    };
    if !matches!(signature, 0x1a..=0x1c) {
        return Ok(None);
    }
    if !matches!(read(0x44)?, 1 | 3 | 4) {
        return Ok(None);
    }
    write(0x61, 0)?;
    write(0x21, 0)?;
    let mut info = [0; 32];
    for byte in &mut info {
        *byte = read(0x40)?
    }
    if crc(&info) != read(0x42)? {
        return Err("Checksum de identificação divergente. Nova tentativa automática.".into());
    }
    if u16::from_le_bytes([info[0], info[1]]) != 0x1b1c
        || !matches!(u16::from_le_bytes([info[2], info[3]]), 0x0100 | 0x0101)
    {
        return Ok(None);
    }
    Ok(Some(info))
}
fn fusion2_packet([r, g, b]: [u8; 3]) -> [u8; 32] {
    let mut data = [0; 32];
    for start in [0, 16] {
        data[start + 1] = 4;
        data[start + 2] = 100;
        data[start + 4] = b;
        data[start + 5] = g;
        data[start + 6] = r;
    }
    data
}
fn update_fusion_image(image: &mut [[u8; 16]; 10], zone: Option<u8>, color: [u8; 3]) {
    let packet = fusion2_packet(color);
    for (i, slot) in image.iter_mut().enumerate() {
        let selected = match zone {
            None => true,
            Some(10) => !matches!(i, 7 | 8),
            Some(z) => i == z as usize,
        };
        if selected {
            slot.copy_from_slice(&packet[..16])
        }
    }
}
fn effect([r, g, b]: [u8; 3]) -> [u8; 20] {
    let mut data = [0; 20];
    data[..12].copy_from_slice(&[0x10, 0, 1, 0, r, g, b, 100, r, g, b, 100]);
    data
}
fn crc(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in bytes {
        crc ^= b;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 128 != 0 { 7 } else { 0 }
        }
    }
    crc
}
fn ram_direct(palette: &[[u8; 3]]) -> [u8; 32] {
    let mut data = [0; 32];
    data[0] = 10;
    for led in 0..10 {
        data[1 + 3 * led..4 + 3 * led].copy_from_slice(&crate::sample(palette, led, 10));
    }
    data[31] = crc(&data[..31]);
    data
}
fn ram_words(data: &[u8]) -> Vec<(u8, u16)> {
    let mut result = Vec::new();
    for (i, part) in data.chunks(5).enumerate() {
        let mut a = if i == 0 { 0x90 } else { 0xa0 };
        let value = u16::from_le_bytes([part[0], *part.get(1).unwrap_or(&0)]);
        let mut b = 0;
        if let Some(&packed) = part.get(2) {
            a |= packed & 15;
            b = 0xa0 | (packed >> 4)
        }
        result.push((a, value));
        if b != 0 {
            result.push((
                b,
                u16::from_le_bytes([*part.get(3).unwrap_or(&0), *part.get(4).unwrap_or(&0)]),
            ))
        }
    }
    result
}
fn ram_color(bus: &Driver, address: u8, protocol: u8, palette: &[[u8; 3]]) -> Result<(), String> {
    if protocol >= 4 {
        let data = ram_direct(palette);
        if bus.block(address, 0x31, &data).is_err() {
            for (reg, value) in ram_words(&data) {
                bus.word(address, reg, value)?
            }
        }
        return Ok(());
    }
    upload_ram(bus, address, &effect(palette[0]), 1)?;
    let mut data = [0; 40];
    for led in 0..10 {
        data[led * 4..led * 4 + 3].copy_from_slice(&crate::sample(palette, led, 10));
        data[led * 4 + 3] = 255;
    }
    upload_ram(bus, address, &data, 2)
}
fn upload_ram(bus: &Driver, address: u8, data: &[u8], id: u8) -> Result<(), String> {
    ram_ready(bus, address)?;
    bus.write(address, 0x0b, 0)?;
    bus.write(address, 0x21, 0)?;
    for &b in data {
        bus.write(address, 0x20, b)?
    }
    if bus.read(address, 0x42)? != crc(data) {
        return Err("RAM recusou o checksum da cor.".into());
    }
    bus.write(address, 0x82, id)?;
    ram_ready(bus, address)
}
fn ram_ready(bus: &Driver, address: u8) -> Result<(), String> {
    for _ in 0..50 {
        if bus.read(address, 0x30)? & 8 == 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err("RAM ocupada após o envio".into())
}
fn fusion_color(bus: &Driver, ch: u8, color: [u8; 3]) -> Result<(), String> {
    bus.write(0x28, 0xf0, 0)?;
    bus.write(0x28, 2, 9)?;
    bus.write(0x28, 0xf0, 1)?;
    for (i, v) in color.into_iter().enumerate() {
        bus.write(0x28, ch * 8 + i as u8, v)?
    }
    bus.write(0x28, ch * 8 + 3, 1)?;
    bus.write(0x28, 0xf0, 0)?;
    bus.write(0x28, ch * 16 + 3, 0x10)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture_ram(fail: bool, bad_crc: bool) -> Result<Option<[u8; 32]>, String> {
        let mut info = [0; 32];
        info[..4].copy_from_slice(&[0x1c, 0x1b, 0, 1]);
        info[28] = 4;
        let mut index = 0;
        identify_ram(
            |reg| match reg {
                0x43 => Ok(0x1a),
                0x44 => Ok(4),
                0x40 => {
                    if fail && index == 5 {
                        return Err("Falha transitória do módulo".into());
                    }
                    let value = info[index];
                    index += 1;
                    Ok(value)
                }
                0x42 => Ok(crc(&info) ^ u8::from(bad_crc)),
                _ => Err("Leitura inesperada".into()),
            },
            |reg, value| {
                assert!(matches!(reg, 0x61 | 0x21));
                assert_eq!(value, 0);
                Ok(())
            },
        )
    }
    #[test]
    fn ram_identification_failure_is_local_to_the_probe() {
        let first = fixture_ram(false, false).unwrap().unwrap();
        assert_eq!(first[28], 4);
        assert!(fixture_ram(true, false).is_err());
        assert!(fixture_ram(false, false).unwrap().is_some());
    }
    #[test]
    fn invalid_ram_identity_is_not_exposed_as_a_working_controller() {
        assert!(fixture_ram(false, true).is_err());
    }
    #[test]
    fn ram_direct_crc_and_last_led() {
        let packet = ram_direct(&[[1, 2, 3], [40, 50, 60]]);
        assert_eq!(packet[0], 10);
        assert_eq!(&packet[1..4], &[1, 2, 3]);
        assert_eq!(&packet[28..31], &[40, 50, 60]);
        assert_eq!(crc(&packet), 0);
        // The alternate write protocol must retain every byte including CRC.
        let words = ram_words(&packet);
        let mut decoded = Vec::new();
        for pair in words.chunks(2) {
            decoded.extend(pair[0].1.to_le_bytes());
            if pair.len() == 2 {
                decoded.push((pair[0].0 & 15) | ((pair[1].0 & 15) << 4));
                decoded.extend(pair[1].1.to_le_bytes());
            }
        }
        assert_eq!(&decoded[..32], &packet);
    }
    #[test]
    fn separate_argb_channels_preserve_neighbour() {
        let mut image = [[0; 16]; 10];
        update_fusion_image(&mut image, None, [9, 8, 7]);
        update_fusion_image(&mut image, Some(7), [100, 0, 0]);
        update_fusion_image(&mut image, Some(8), [0, 100, 0]);
        assert_eq!(&image[7][4..7], &[0, 0, 100]);
        assert_eq!(&image[8][4..7], &[0, 100, 0]);
        assert_eq!(&image[6][4..7], &[7, 8, 9]);
        update_fusion_image(&mut image, Some(10), [1, 2, 3]);
        assert_eq!(&image[7][4..7], &[0, 0, 100]);
        assert_eq!(&image[9][4..7], &[3, 2, 1]);
    }
    #[test]
    fn fusion2_paired_payload() {
        let data = fusion2_packet([12, 34, 56]);
        assert_eq!(&data[..16], &data[16..]);
        assert_eq!(&data[1..7], &[4, 100, 0, 56, 34, 12]);
    }
    #[test]
    fn static_effect_checksum() {
        let data = effect([23, 74, 100]);
        assert_eq!(&data[4..8], &[23, 74, 100, 100]);
        assert_eq!(&data[8..12], &[23, 74, 100, 100]);
        assert_eq!(crc(b"123456789"), 0xf4);
        assert_eq!(&data[12..], &[0; 8]);
    }
}
