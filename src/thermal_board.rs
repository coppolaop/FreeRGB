//! B450 AORUS M / IT8686E only. No generic register-write API.
use crate::pawn::Module;
use serde::{Deserialize, Serialize};
const PWM: [u8; 3] = [0x15, 0x16, 0x17];
const EXT: [u8; 3] = [0x63, 0x6b, 0x73];
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Saved {
    pub base: u16,
    pub control: [u8; 3],
    pub duty: [u8; 3],
    pub main: u8,
}
pub struct Board {
    io: Module,
    base: u16,
}
impl Board {
    pub fn discover() -> Result<Self, String> {
        if !crate::smbus::b450_aorus_m() {
            return Err("Modelo de placa-mãe ainda sem controlador PWM nativo".into());
        }
        let io = Module::open(
            include_bytes!("../vendor/pawnio/LpcIO.bin"),
            "Access_ISABUS.HTP.Method",
        )?;
        let _lock = io.lock()?;
        io.call(b"ioctl_select_slot\0", &[0], &mut [])?;
        for v in [0x87, 0x01, 0x55, 0x55] {
            io.call(b"ioctl_pio_outb\0", &[0x2e, v], &mut [])?;
        }
        let probe = (|| {
            let mut id = [0];
            io.call(b"ioctl_superio_inw\0", &[0x20], &mut id)?;
            if id[0] != 0x8686 {
                return Err(format!("SuperIO {:04X} sem mapeamento validado", id[0]));
            }
            io.call(b"ioctl_find_bars\0", &[], &mut [])?;
            io.call(b"ioctl_superio_outb\0", &[7, 4], &mut [])?;
            let mut base = [0];
            io.call(b"ioctl_superio_inw\0", &[0x60], &mut base)?;
            let mut verify = [0];
            io.call(b"ioctl_superio_inw\0", &[0x60], &mut verify)?;
            if base != verify || base[0] < 0x100 || base[0] & 0xf007 != 0 {
                return Err("Base SuperIO inválida".into());
            }
            Ok(base[0] as u16)
        })();
        let exit = io.call(b"ioctl_superio_outb\0", &[2, 2], &mut []);
        let base = probe?;
        exit?;
        drop(_lock);
        let board = Self { io, base };
        let _lock = board.io.lock()?;
        if ![0x90, 0x7f].contains(&board.read(0x58)?) || board.read(0)? & 0x10 == 0 {
            return Err("Identidade do monitor ITE inválida".into());
        }
        drop(_lock);
        Ok(board)
    }
    fn read(&self, reg: u8) -> Result<u8, String> {
        self.io.call(
            b"ioctl_pio_outb\0",
            &[(self.base + 5) as u64, reg as u64],
            &mut [],
        )?;
        let mut out = [0];
        self.io
            .call(b"ioctl_pio_inb\0", &[(self.base + 6) as u64], &mut out)?;
        let mut index = [0];
        self.io
            .call(b"ioctl_pio_inb\0", &[(self.base + 5) as u64], &mut index)?;
        if index[0] != reg as u64 {
            return Err("Leitura ITE concorrente".into());
        }
        Ok(out[0] as u8)
    }
    fn write(&self, reg: u8, value: u8) -> Result<(), String> {
        self.io.call(
            b"ioctl_pio_outb\0",
            &[(self.base + 5) as u64, reg as u64],
            &mut [],
        )?;
        self.io.call(
            b"ioctl_pio_outb\0",
            &[(self.base + 6) as u64, value as u64],
            &mut [],
        )?;
        if self.read(reg)? != value {
            return Err("ITE recusou a configuração ou outro aplicativo a substituiu".into());
        }
        Ok(())
    }
    pub fn snapshot(&self) -> Result<Saved, String> {
        let _lock = self.io.lock()?;
        let mut control = [0; 3];
        let mut duty = [0; 3];
        for i in 0..3 {
            control[i] = self.read(PWM[i])?;
            duty[i] = self.read(EXT[i])?;
        }
        Ok(Saved {
            base: self.base,
            control,
            duty,
            main: self.read(0x13)?,
        })
    }
    pub fn telemetry(
        &self,
    ) -> Result<(Vec<(String, f64)>, Vec<(Option<u32>, Option<f64>)>), String> {
        let _lock = self.io.lock()?;
        let mut temps = Vec::new();
        for (index, name) in [
            (0, "Sistema"),
            (1, "Chipset"),
            (2, "CPU · soquete"),
            (4, "VRM MOS"),
            (5, "VSoC MOS"),
        ] {
            let v = self.read(0x29 + index)? as i8;
            if v > 0 && v < 127 {
                temps.push((name.into(), v as f64));
            }
        }
        let mut fans = Vec::new();
        for i in 0..3 {
            let count =
                self.read(0x0d + i as u8)? as u16 | ((self.read(0x18 + i as u8)? as u16) << 8);
            let rpm = if count <= 0x3f {
                None
            } else if count == 65535 {
                Some(0)
            } else {
                Some(675000 / count as u32)
            };
            let duty = if self.read(PWM[i])? & 128 != 0 {
                None
            } else {
                Some(self.read(EXT[i])? as f64 * 100. / 255.)
            };
            fans.push((rpm, duty));
        }
        Ok((temps, fans))
    }
    pub fn set(&self, index: usize, duty: f64) -> Result<(), String> {
        if index >= 3 || !duty.is_finite() || !(30.0..=100.0).contains(&duty) {
            return Err("PWM fora dos limites de segurança".into());
        }
        let _lock = self.io.lock()?;
        let main = self.read(0x13)?;
        self.write(0x13, main | (1 << index))?;
        let control = self.read(PWM[index])?;
        self.write(PWM[index], control & 127)?;
        self.write(EXT[index], (duty * 255. / 100.).round() as u8)
    }
    pub fn restore_channel(&self, saved: &Saved, index: usize) -> Result<(), String> {
        if saved.base != self.base || index >= 3 {
            return Err("Identidade de recuperação da placa-mãe divergente".into());
        }
        // A previous manual duty is not an autonomous thermal fallback.
        // Keep full cooling when no firmware automatic policy was captured.
        if saved.control[index] & 128 == 0 {
            return self.set(index, 100.);
        }
        let _lock = self.io.lock()?;
        self.write(EXT[index], saved.duty[index])?;
        self.write(PWM[index], saved.control[index])?;
        let current = self.read(0x13)?;
        self.write(
            0x13,
            (current & !(1 << index)) | (saved.main & (1 << index)),
        )
    }
}
pub struct Cpu(Module);
impl Cpu {
    pub fn discover() -> Result<Self, String> {
        Ok(Self(Module::open(
            include_bytes!("../vendor/pawnio/AMDFamily17.bin"),
            "Access_PCI",
        )?))
    }
    pub fn temperature(&self) -> Result<f64, String> {
        let _lock = self.0.lock()?;
        let mut value = [0];
        self.0.call(b"ioctl_read_smn\0", &[0x59800], &mut value)?;
        let raw = value[0] as u32;
        let temp =
            ((raw >> 21) & 0x7ff) as f64 * 0.125 - if raw & (1 << 19) != 0 { 49.0 } else { 0.0 };
        if !(0.0..125.0).contains(&temp) {
            return Err("Temperatura CPU inválida".into());
        }
        Ok(temp)
    }
}
