//! Opt-in Stream Deck transport. Only six K95 macro bits leave this module.
use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, AtomicU16, Ordering},
        mpsc, Mutex, OnceLock,
    },
    time::Duration,
};
static ENABLED: AtomicBool = AtomicBool::new(false);
static LAST: AtomicU16 = AtomicU16::new(0);
static TX: OnceLock<Mutex<mpsc::Sender<[u8; 2]>>> = OnceLock::new();
pub const GKEYS: [usize; 6] = [120, 121, 122, 123, 124, 125]; // ckb-next keymap.c array indices, NOT LED IDs.
pub fn gkey_routing(enabled: bool) -> [[u8; 65]; 2] {
    let mut routing = [0; 65];
    routing[1..4].copy_from_slice(&[7, 0x40, 6]);
    for (i, key) in GKEYS.iter().enumerate() {
        routing[5 + i * 2] = *key as u8;
        routing[6 + i * 2] = if enabled { 0x40 } else { 0x80 };
    }
    let mut commit = [0; 65];
    commit[1..6].copy_from_slice(&[7, 5, 2, 0, 3]);
    [routing, commit]
}
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}
pub fn mask(report: &[u8]) -> Option<u8> {
    if report.len() != 64 || report[0] != 3 {
        return None;
    }
    Some(GKEYS.iter().enumerate().fold(0, |bits, (i, k)| {
        bits | (((report[1 + k / 8] >> (k % 8)) & 1) << i)
    }))
}
pub fn publish(online: bool, keys: u8) {
    let keys = if online { keys & 63 } else { 0 };
    let state = ((online as u16) << 8) | keys as u16;
    if LAST.swap(state, Ordering::Relaxed) == state {
        return;
    }
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send([online as u8, keys]);
    }
}
pub struct Bridge {
    host: Child,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        ENABLED.store(false, Ordering::Relaxed);
        let _ = self.host.kill();
        let _ = self.host.wait();
    }
}
pub fn start(simulate: bool) -> Result<Bridge, String> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 28796))
        .map_err(|e| format!("Porta da ponte Stream Deck: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let host_path = exe.parent().unwrap().join("iCUE.exe");
    if !host_path.exists() {
        return Err(format!(
            "Host de compatibilidade ausente: {}",
            host_path.display()
        ));
    }
    use std::os::windows::process::CommandExt;
    let host = Command::new(host_path)
        .arg(std::process::id().to_string())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| e.to_string())?;
    TX.set(Mutex::new(tx))
        .map_err(|_| "Ponte já iniciada".to_string())?;
    ENABLED.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        let mut clients: Vec<TcpStream> = Vec::new();
        let mut state = [simulate as u8, 0];
        loop {
            while let Ok((mut client, _)) = listener.accept() {
                let _ = client.set_nodelay(true);
                let _ = client.set_write_timeout(Some(Duration::from_millis(50)));
                if client
                    .write_all(b"FreeRGB-GKeys-v1\n")
                    .and_then(|_| client.write_all(&state))
                    .is_ok()
                {
                    clients.push(client)
                }
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(next) => {
                    if next != state {
                        state = next;
                        clients.retain_mut(|c| c.write_all(&state).is_ok());
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
    });
    Ok(Bridge { host })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn companion_routes_and_restores_only_the_six_macro_keys() {
        let enabled = gkey_routing(true);
        let restored = gkey_routing(false);
        assert_eq!(&enabled[0][1..5], &[7, 0x40, 6, 0]);
        for (i, key) in GKEYS.iter().enumerate() {
            assert_eq!(enabled[0][5 + i * 2] as usize, *key);
            assert_eq!(enabled[0][6 + i * 2], 0x40);
            assert_eq!(restored[0][6 + i * 2], 0x80);
        }
        assert!(enabled[0][17..].iter().all(|b| *b == 0));
        assert_eq!(&enabled[1][1..6], &[7, 5, 2, 0, 3]);
        assert_eq!(enabled[1], restored[1]);
    }
    #[test]
    fn six_macro_bits_are_isolated_from_normal_keys() {
        for key in 0..152 {
            let mut r = [0; 64];
            r[0] = 3;
            r[1 + key / 8] |= 1 << (key % 8);
            assert_eq!(
                mask(&r),
                Some(GKEYS.iter().position(|k| *k == key).map_or(0, |i| 1 << i))
            );
        }
        assert_eq!(mask(&[]), None);
        assert_eq!(mask(&[0; 64]), None);
        let mut r = [255; 64];
        r[0] = 3;
        assert_eq!(mask(&r), Some(63));
    }
}
