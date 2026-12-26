//! Native thermal worker, persisted policy and independent recovery supervisor.
use crate::{
    corsair::{balanced_hydro, HydroFan, Usb},
    thermal_board::{Board, Cpu, Saved},
    thermal_gpu::Gpu,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Point {
    pub temperature: f64,
    pub duty: f64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Policy {
    pub name: String,
    pub mode: String,
    pub source: String,
    pub fixed: f64,
    pub points: Vec<Point>,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: "balanced".into(),
            source: "recommended".into(),
            fixed: 70.,
            points: vec![],
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub channels: BTreeMap<String, Policy>,
    pub pump: u8,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            channels: BTreeMap::new(),
            pump: 1,
        }
    }
}
#[derive(Clone, Serialize, Default)]
pub struct Sensor {
    pub id: String,
    pub name: String,
    pub value: f64,
    pub critical: f64,
}
#[derive(Clone, Serialize, Default)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub device: String,
    pub rpm: Option<u32>,
    pub actual: Option<f64>,
    pub requested: Option<f64>,
    pub minimum: f64,
    pub maximum: f64,
    pub controllable: bool,
    pub status: String,
    pub policy: Policy,
}
#[derive(Clone, Serialize, Default)]
pub struct Snapshot {
    pub sensors: Vec<Sensor>,
    pub channels: Vec<Channel>,
    pub errors: Vec<String>,
    pub config: Config,
    pub testing: Option<String>,
    pub guard: bool,
    pub updated: u64,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Recovery {
    pub version: u8,
    pub owner: u32,
    pub board: Option<Saved>,
    #[serde(default)]
    pub board_channels: BTreeSet<usize>,
    pub gpu_identity: String,
    pub gpu: BTreeSet<u32>,
    pub hydro: bool,
}
struct Test {
    channel: String,
    start: Instant,
}
pub struct Cooling {
    pub snapshot: Snapshot,
    config: Config,
    board: Option<Board>,
    cpu: Option<Cpu>,
    gpu: Option<Gpu>,
    last_probe: Option<Instant>,
    last_tick: Option<Instant>,
    last_duty: BTreeMap<String, f64>,
    owned: BTreeSet<String>,
    recovery: Recovery,
    guard: Option<Child>,
    test: Option<Test>,
    force: bool,
    last_hydro: Option<String>,
    pub stopping: bool,
    faults: BTreeMap<String, String>,
    persistent_errors: Vec<String>,
    read_only: bool,
    probe_errors: Vec<String>,
}
pub fn directory() -> PathBuf {
    std::env::current_exe().unwrap().with_file_name(
        if cfg!(debug_assertions)
            && std::env::args().any(|a| a == "--guard-selftest" || a == "--guard-selftest-child")
        {
            "FreeRGB-guard-selftest"
        } else {
            "FreeRGB-data"
        },
    )
}
fn file(name: &str) -> PathBuf {
    directory().join(name)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileExW(old: *const u16, new: *const u16, flags: u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> usize;
    fn WaitForSingleObject(handle: usize, ms: u32) -> u32;
    fn CloseHandle(handle: usize) -> i32;
}
pub fn save_json(name: &str, value: &impl Serialize) -> Result<(), String> {
    std::fs::create_dir_all(directory()).map_err(|e| e.to_string())?;
    let dest = file(name);
    let temp = dest.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = std::fs::File::create(&temp).map_err(|e| e.to_string())?;
    use std::io::Write;
    f.write_all(&serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    drop(f);
    let old: Vec<_> = temp
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let new: Vec<_> = dest
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    if unsafe { MoveFileExW(old.as_ptr(), new.as_ptr(), 1 | 8) } == 0 {
        return Err("Não foi possível salvar a configuração térmica".into());
    }
    Ok(())
}
pub fn curve(kind: &str) -> Vec<Point> {
    let data = match kind {
        "liquid" => vec![
            (25., 35.),
            (30., 40.),
            (35., 55.),
            (40., 75.),
            (45., 100.),
            (55., 100.),
            (60., 100.),
        ],
        "gpu" => vec![(30., 30.), (50., 40.), (65., 60.), (75., 80.), (85., 100.)],
        _ => vec![(30., 35.), (50., 45.), (65., 65.), (80., 90.), (90., 100.)],
    };
    data.into_iter()
        .map(|(temperature, duty)| Point { temperature, duty })
        .collect()
}
pub fn interpolate(points: &[Point], temperature: f64) -> f64 {
    if points.is_empty() {
        return 100.;
    }
    if temperature <= points[0].temperature {
        return points[0].duty;
    }
    for pair in points.windows(2) {
        if temperature <= pair[1].temperature {
            let a = &pair[0];
            let b = &pair[1];
            return a.duty
                + (b.duty - a.duty) * (temperature - a.temperature)
                    / (b.temperature - a.temperature);
        }
    }
    points.last().unwrap().duty
}
fn validate(config: &Config) -> Result<(), String> {
    if config.pump > 2 || config.channels.len() > 128 {
        return Err("Configuração térmica inválida".into());
    }
    for (id, p) in &config.channels {
        if id.len() > 128
            || p.name.chars().count() > 80
            || !["hardware", "balanced", "curve", "fixed"].contains(&p.mode.as_str())
            || p.source.len() > 128
            || !p.fixed.is_finite()
            || !(30.0..=100.0).contains(&p.fixed)
        {
            return Err("Modo ou velocidade inválida".into());
        }
        if p.points.len() > 7
            || p.points.iter().any(|p| {
                !p.temperature.is_finite()
                    || !p.duty.is_finite()
                    || !(0.0..=120.0).contains(&p.temperature)
                    || !(30.0..=100.0).contains(&p.duty)
            })
            || p.points
                .windows(2)
                .any(|w| w[0].temperature >= w[1].temperature || w[0].duty > w[1].duty)
            || p.mode == "curve" && p.points.len() < 2
        {
            return Err("A curva precisa de 2 a 7 pontos crescentes, entre 30% e 100%".into());
        }
    }
    Ok(())
}
impl Cooling {
    pub fn read_only(&mut self) {
        self.config = Config::default();
        self.recovery = Recovery::default();
        self.read_only = true;
    }
    pub fn startup_recovery(&mut self, usb: &mut Usb) {
        if let Err(e) = recover(usb) {
            self.config.enabled = false;
            self.persistent_errors
                .push(format!("Recuperação pendente: {e}"));
        }
    }
    pub fn new() -> Self {
        let mut config = std::fs::read(file("cooling.json"))
            .ok()
            .and_then(|v| serde_json::from_slice::<Config>(&v).ok())
            .filter(|c| validate(c).is_ok())
            .unwrap_or_default();
        config.pump = config.pump.min(2);
        Self {
            snapshot: Snapshot::default(),
            config,
            board: None,
            cpu: None,
            gpu: None,
            last_probe: None,
            last_tick: None,
            last_duty: BTreeMap::new(),
            owned: BTreeSet::new(),
            recovery: Recovery {
                version: 1,
                owner: std::process::id(),
                ..Default::default()
            },
            guard: None,
            test: None,
            force: true,
            last_hydro: None,
            stopping: false,
            faults: BTreeMap::new(),
            persistent_errors: Vec::new(),
            read_only: false,
            probe_errors: Vec::new(),
        }
    }
    pub fn configure(&mut self, config: Config) -> Result<(), String> {
        validate(&config)?;
        if self.read_only {
            return Err("Modo somente leitura".into());
        }
        if !self.persistent_errors.is_empty() && config.enabled {
            return Err(self.persistent_errors.join("; "));
        }
        if config.enabled {
            for (id, p) in &config.channels {
                let channel = self.snapshot.channels.iter().find(|c| &c.id == id);
                if let Some(c) = channel {
                    if p.mode != "hardware" && !c.controllable {
                        return Err(format!("{} indisponível para controle", c.name));
                    }
                    if p.mode == "curve"
                        && (p.source == "recommended" || p.source == "hydro.liquid")
                        && id.starts_with("hydro.")
                        && p.points
                            .last()
                            .is_none_or(|p| p.temperature != 60. || p.duty != 100.)
                    {
                        return Err("Curva do líquido deve terminar em 60°C / 100%".into());
                    }
                }
            }
        }
        save_json("cooling.json", &config)?;
        if config.enabled {
            let _ = std::fs::remove_file(file("guard-tripped"));
        }
        self.config = config;
        self.faults.clear();
        self.force = true;
        self.test = None;
        Ok(())
    }
    pub fn test(&mut self, id: String) -> Result<(), String> {
        if self.read_only || !self.persistent_errors.is_empty() {
            return Err("Recuperação pendente ou modo somente leitura".into());
        }
        if self.stopping {
            return Err("Encerramento em andamento".into());
        }
        let c = self
            .snapshot
            .channels
            .iter()
            .find(|c| c.id == id)
            .ok_or("Canal não detectado")?;
        if !c.controllable {
            return Err("Canal não disponível para teste".into());
        }
        if self.test.is_some() {
            return Err("Já existe um teste em andamento".into());
        }
        self.test = Some(Test {
            channel: id,
            start: Instant::now(),
        });
        let _ = std::fs::remove_file(file("guard-tripped"));
        let _ = std::fs::remove_file(file("guard-clean"));
        self.faults.clear();
        self.force = true;
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.test = None;
        self.force = true;
    }
    fn supervisor(&mut self) -> Result<(), String> {
        if let Some(child) = &mut self.guard {
            if child.try_wait().map_err(|e| e.to_string())?.is_none()
                && std::fs::read_to_string(file("guard-ready"))
                    .ok()
                    .is_some_and(|s| s == std::process::id().to_string())
            {
                return Ok(());
            }
            self.guard = None;
            return Err("Supervisor de proteção foi encerrado".into());
        }
        std::fs::create_dir_all(directory()).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(file("guard-ready"));
        let _ = std::fs::remove_file(file("guard-tripped"));
        save_json("heartbeat.json", &now())?;
        let child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .args(["--cooling-guard", &std::process::id().to_string()])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        self.guard = Some(child);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if std::fs::read_to_string(file("guard-ready"))
                .ok()
                .is_some_and(|s| s == std::process::id().to_string())
            {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Err("Supervisor de recuperação não confirmou a inicialização".into())
    }
    fn journal(&self) -> Result<(), String> {
        save_json("recovery.json", &self.recovery)
    }
    pub fn tick(&mut self, usb: &mut Usb) {
        if self.stopping {
            return;
        }
        let tick = Instant::now();
        let elapsed = self
            .last_tick
            .map(|last| tick.duration_since(last))
            .unwrap_or_default();
        self.last_tick = Some(tick);
        let mut errors = self.persistent_errors.clone();
        if !self.read_only && file("guard-tripped").exists() {
            self.config.enabled = false;
            self.test = None;
            errors.push("Proteção acionada pelo supervisor. Reative o controle após verificar o diagnóstico.".into());
            let _ = save_json("cooling.json", &self.config);
        }
        if elapsed > Duration::from_secs(8) && !self.owned.is_empty() {
            if let Err(e) = self.restore(usb) {
                errors.push(e)
            }
            self.force = true;
        }
        // Read-only detection retries independently from lighting discovery.
        if self
            .last_probe
            .is_none_or(|t| t.elapsed() > Duration::from_secs(30))
        {
            self.last_probe = Some(tick);
            self.probe_errors.clear();
            {
                match Board::discover() {
                    Ok(b) => self.board = Some(b),
                    Err(e) => self.probe_errors.push(e),
                }
            }
            if self.cpu.is_none() {
                match Cpu::discover() {
                    Ok(cpu) => self.cpu = Some(cpu),
                    Err(e) => self.probe_errors.push(format!("Sensor CPU: {e}")),
                }
            }
            {
                match Gpu::discover() {
                    Ok(g) => self.gpu = Some(g),
                    Err(e) => self.probe_errors.push(e),
                }
            }
        }
        errors.extend(self.probe_errors.clone());
        let mut sensors = Vec::new();
        let mut channels = Vec::new();
        if let Some(cpu) = &self.cpu {
            match cpu.temperature() {
                Ok(value) => sensors.push(Sensor {
                    id: "cpu.package".into(),
                    name: "CPU · Tctl".into(),
                    value,
                    critical: 90.,
                }),
                Err(e) => errors.push(e),
            }
        }
        if let Some(board) = &self.board {
            match board.telemetry() {
                Ok((temps, fans)) => {
                    for (name, value) in temps {
                        let (id, critical) = match name.as_str() {
                            "CPU · soquete" => ("cpu", 85.),
                            "Sistema" => ("system", 65.),
                            "Chipset" => ("chipset", 85.),
                            "VRM MOS" => ("vrm", 95.),
                            _ => ("vsoc", 95.),
                        };
                        sensors.push(Sensor {
                            id: format!("board.{id}"),
                            name,
                            value,
                            critical,
                        });
                    }
                    for (i, (rpm, actual)) in fans.into_iter().enumerate() {
                        channels.push(Channel {
                            id: format!("board.{i}"),
                            name: ["CPU FAN", "SYS FAN 1", "SYS FAN 2"][i].into(),
                            device: "Placa-mãe · IT8686E".into(),
                            rpm,
                            actual,
                            minimum: 30.,
                            maximum: 100.,
                            controllable: true,
                            ..Default::default()
                        });
                    }
                }
                Err(e) => errors.push(e),
            }
        }
        if let Some(gpu) = &self.gpu {
            match gpu.telemetry() {
                Ok((temps, fans)) => {
                    for (name, value) in temps {
                        let id = format!("gpu.{}", name.split_whitespace().last().unwrap_or("1"));
                        sensors.push(Sensor {
                            id,
                            name,
                            value,
                            critical: 85.,
                        });
                    }
                    for (id, rpm, actual, min, max, controllable) in fans {
                        channels.push(Channel {
                            id: format!("gpu.{id}"),
                            name: format!("GPU · canal {id}"),
                            device: "MSI RTX 4070 · NVIDIA".into(),
                            rpm: Some(rpm),
                            actual: Some(actual),
                            minimum: min,
                            maximum: max,
                            controllable,
                            status: if controllable {
                                String::new()
                            } else {
                                "Driver sem escrita compatível".into()
                            },
                            ..Default::default()
                        });
                    }
                }
                Err(e) => errors.push(e),
            }
        }
        match usb.cooling_status() {
            Ok(status) => {
                sensors.push(Sensor {
                    id: "hydro.liquid".into(),
                    name: "H115i · líquido".into(),
                    value: status.temperature,
                    critical: 55.,
                });
                for i in 0..2 {
                    channels.push(Channel {
                        id: format!("hydro.{i}"),
                        name: format!("H115i · ventoinha {}", i + 1),
                        device: "Water cooler".into(),
                        rpm: Some(status.rpm[i]),
                        actual: Some(status.duty[i]),
                        minimum: 30.,
                        maximum: 100.,
                        controllable: status.supported,
                        status: if status.supported {
                            String::new()
                        } else {
                            "Firmware H115i anterior a 1.1 sem controle validado".into()
                        },
                        ..Default::default()
                    });
                }
                channels.push(Channel {
                    id: "hydro.pump".into(),
                    name: "H115i · bomba".into(),
                    device: "Water cooler".into(),
                    rpm: Some(status.rpm[2]),
                    actual: Some(status.duty[2]),
                    status: "Modo da bomba configurado com o cooler".into(),
                    ..Default::default()
                });
            }
            Err(e) => {
                if usb.has_cooler() || self.recovery.hydro {
                    errors.push(format!("H115i: {e}"));
                }
            }
        }
        if self
            .test
            .as_ref()
            .is_some_and(|t| t.start.elapsed() > Duration::from_secs(12))
        {
            self.cancel();
        }
        let active = self.config.enabled || self.test.is_some();
        if active {
            if let Err(e) = self.supervisor() {
                errors.push(e);
                self.config.enabled = false;
                self.test = None;
            }
        }
        if self.guard.is_some() {
            if let Err(e) = save_json("heartbeat.json", &now()) {
                errors.push(e);
                self.config.enabled = false;
                self.test = None;
            }
        }
        if !(self.config.enabled || self.test.is_some()) && !self.owned.is_empty() {
            if let Err(e) = self.restore(usb) {
                errors.push(e)
            }
        }
        let mut hydro = [balanced_hydro(), balanced_hydro()];
        let mut hydro_active = false;
        let wants_hydro = channels.iter().any(|c| {
            c.id.starts_with("hydro.")
                && c.controllable
                && (self.test.as_ref().is_some_and(|t| t.channel == c.id)
                    || self.config.enabled
                        && self
                            .config
                            .channels
                            .get(&c.id)
                            .is_none_or(|p| p.mode != "hardware"))
        });
        if !wants_hydro {
            if let Some(id) = self
                .owned
                .iter()
                .find(|id| id.starts_with("hydro."))
                .cloned()
            {
                if let Err(e) = self.restore_channel(&id, usb) {
                    errors.push(e)
                }
            }
        }
        // A transport failure must recover previously owned channels even when
        // its telemetry disappeared from this cycle.
        for id in self.owned.clone() {
            if !channels.iter().any(|c| c.id == id && c.controllable) {
                if let Err(e) = self.restore_channel(&id, usb) {
                    errors.push(format!("{id}: {e}"));
                }
            }
        }
        for channel in &mut channels {
            let policy = self
                .config
                .channels
                .get(&channel.id)
                .cloned()
                .unwrap_or_default();
            channel.policy = policy.clone();
            if !policy.name.is_empty() {
                channel.name = policy.name.clone();
            }
            if !channel.controllable {
                continue;
            }
            if let Some(error) = self.faults.get(&channel.id) {
                channel.status =
                    format!("Proteção: {error}. Reaplique os ajustes após verificar o conflito.");
                errors.push(format!("{}: {error}", channel.name));
                if let Err(e) = self.restore_channel(&channel.id, usb) {
                    errors.push(e);
                }
                continue;
            }
            let testing = self.test.as_ref().filter(|t| t.channel == channel.id);
            let enabled = (self.config.enabled && policy.mode != "hardware") || testing.is_some();
            if !enabled {
                channel.status = if channel.id.starts_with("hydro.") && wants_hydro {
                    "Curva local segura do cooler".into()
                } else {
                    "Controle original do hardware".into()
                };
                if !channel.id.starts_with("hydro.") && self.owned.contains(&channel.id) {
                    if let Err(e) = self.restore_channel(&channel.id, usb) {
                        channel.status = e.clone();
                        errors.push(e)
                    }
                }
                continue;
            }
            // Keep the card's own Zero Frozr policy at idle. A hysteresis band
            // avoids repeatedly switching between automatic and manual mode.
            if channel.id.starts_with("gpu.")
                && policy.mode == "balanced"
                && (policy.source == "recommended" || policy.source == "gpu.1")
                && testing.is_none()
                && !sensors.iter().any(|s| s.value >= s.critical)
                && sensors.iter().find(|s| s.id == "gpu.1").is_some_and(|s| {
                    s.value
                        < if self.owned.contains(&channel.id) {
                            45.
                        } else {
                            50.
                        }
                })
            {
                if let Err(e) = self.restore_channel(&channel.id, usb) {
                    errors.push(e);
                }
                channel.status = "Equilibrado · automático da GPU em baixa temperatura".into();
                continue;
            }
            if !self.force
                && self.owned.contains(&channel.id)
                && self.last_duty.get(&channel.id).is_some_and(|last| {
                    channel.actual.is_some_and(|actual| {
                        (last - actual).abs()
                            > if channel.id.starts_with("hydro.") {
                                12.
                            } else {
                                4.
                            }
                    }) || channel.id.starts_with("board.") && channel.actual.is_none()
                })
            {
                let error =
                    "Configuração substituída por outro controlador ou pelo hardware".to_string();
                self.faults.insert(channel.id.clone(), error.clone());
                channel.status = format!("Proteção: {error}");
                errors.push(error);
                if let Err(e) = self.restore_channel(&channel.id, usb) {
                    errors.push(e)
                }
                continue;
            }
            let result = demand(
                channel,
                &policy,
                &sensors,
                testing.map(|t| {
                    if t.start.elapsed().as_secs() < 6 {
                        70.
                    } else {
                        90.
                    }
                }),
            );
            let desired = match result {
                Ok(v) => v,
                Err(e) => {
                    channel.status = format!("Proteção: {e}");
                    if let Err(error) = self.restore_channel(&channel.id, usb) {
                        errors.push(error)
                    }
                    errors.push(format!("{}: {e}", channel.name));
                    continue;
                }
            };
            let previous = self.last_duty.get(&channel.id).copied().unwrap_or(desired);
            let mut duty = if testing.is_some() || desired >= previous {
                desired
            } else {
                desired.max(previous - 2. * elapsed.as_secs_f64().min(3.))
            }
            .clamp(channel.minimum, channel.maximum);
            channel.requested = Some(duty);
            if channel.id.starts_with("hydro.") {
                let index = channel
                    .id
                    .rsplit('.')
                    .next()
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                let local = !sensors.iter().any(|s| s.value >= s.critical)
                    && testing.is_none()
                    && policy.mode != "fixed"
                    && (policy.source == "recommended" || policy.source == "hydro.liquid");
                if local {
                    duty = desired;
                    channel.requested = Some(desired);
                }
                hydro[index] = if local {
                    HydroFan::Curve(if policy.mode == "curve" {
                        policy
                            .points
                            .iter()
                            .map(|p| (p.temperature, p.duty))
                            .collect()
                    } else {
                        curve("liquid")
                            .into_iter()
                            .map(|p| (p.temperature, p.duty))
                            .collect()
                    })
                } else {
                    HydroFan::Fixed(duty)
                };
                hydro_active = true;
                channel.status = if local {
                    "Curva no cooler".into()
                } else {
                    "Curva acompanhada pelo FreeRGB".into()
                };
            } else {
                let write = self.force
                    || self
                        .last_duty
                        .get(&channel.id)
                        .is_none_or(|last| (last - duty).abs() >= 1.);
                if write {
                    let result = self.apply_channel(&channel.id, duty);
                    if let Err(e) = result {
                        channel.status = format!("Proteção: {e}");
                        self.faults.insert(channel.id.clone(), e.clone());
                        errors.push(e);
                        if let Err(e) = self.restore_channel(&channel.id, usb) {
                            errors.push(e)
                        }
                        continue;
                    }
                }
                channel.status = "Controle pelo FreeRGB".into();
            }
            self.last_duty.insert(channel.id.clone(), duty);
        }
        if hydro_active {
            let pump = if sensors.iter().any(|s| s.value >= s.critical) {
                2
            } else {
                self.config.pump
            };
            let signature = format!("{hydro:?}:{pump}");
            if self.force || self.last_hydro.as_ref() != Some(&signature) {
                self.recovery.hydro = true;
                let result = self.journal().and_then(|_| usb.cooling_apply(&hydro, pump));
                match result {
                    Ok(()) => {
                        self.last_hydro = Some(signature);
                        for c in channels
                            .iter()
                            .filter(|c| c.id.starts_with("hydro.") && c.controllable)
                        {
                            self.owned.insert(c.id.clone());
                        }
                    }
                    Err(e) => {
                        errors.push(e.clone());
                        for c in channels.iter_mut().filter(|c| c.id.starts_with("hydro.")) {
                            c.status = format!("Falha: {e}");
                            if c.controllable {
                                self.faults.insert(c.id.clone(), e.clone());
                                self.owned.insert(c.id.clone());
                            }
                        }
                        if let Err(e) = usb.cooling_apply(&[balanced_hydro(), balanced_hydro()], 1)
                        {
                            errors.push(format!("Falha ao recuperar H115i: {e}"));
                        }
                        self.last_hydro = None;
                    }
                }
            }
        }
        self.force = false;
        self.snapshot = Snapshot {
            sensors,
            channels,
            errors,
            config: self.config.clone(),
            testing: self.test.as_ref().map(|t| t.channel.clone()),
            guard: self.guard.is_some(),
            updated: now(),
        };
    }
    fn apply_channel(&mut self, id: &str, duty: f64) -> Result<(), String> {
        if let Some(index) = id
            .strip_prefix("board.")
            .and_then(|s| s.parse::<usize>().ok())
        {
            let board = self.board.as_ref().ok_or("Placa-mãe ausente")?;
            if self.recovery.board.is_none() {
                self.recovery.board = Some(board.snapshot()?);
            }
            self.recovery.board_channels.insert(index);
            self.journal()?;
            self.owned.insert(id.into());
            board.set(index, duty)
        } else if let Some(index) = id.strip_prefix("gpu.").and_then(|s| s.parse::<u32>().ok()) {
            let gpu = self.gpu.as_ref().ok_or("GPU ausente")?;
            self.recovery.gpu_identity = gpu.identity.clone();
            self.recovery.gpu.insert(index);
            self.journal()?;
            self.owned.insert(id.into());
            gpu.set(index, Some(duty))
        } else {
            Err("Canal inválido".into())
        }
    }
    fn restore_channel(&mut self, id: &str, usb: &mut Usb) -> Result<(), String> {
        if !self.owned.contains(id) {
            return Ok(());
        }
        if let Some(index) = id
            .strip_prefix("board.")
            .and_then(|s| s.parse::<usize>().ok())
        {
            let board = self
                .board
                .as_ref()
                .ok_or("Placa-mãe ausente na recuperação")?;
            let saved = self
                .recovery
                .board
                .as_ref()
                .ok_or("Registro de recuperação da placa-mãe ausente")?;
            board.restore_channel(saved, index)?;
        } else if let Some(index) = id.strip_prefix("gpu.").and_then(|s| s.parse::<u32>().ok()) {
            self.gpu
                .as_ref()
                .ok_or("GPU ausente na recuperação")?
                .set(index, None)?;
        } else if id.starts_with("hydro.") {
            usb.cooling_apply(&[balanced_hydro(), balanced_hydro()], 1)?;
            self.last_hydro = None;
            self.owned.retain(|id| !id.starts_with("hydro."));
            self.last_duty.retain(|id, _| !id.starts_with("hydro."));
        }
        self.owned.remove(id);
        self.last_duty.remove(id);
        Ok(())
    }
    pub fn restore(&mut self, usb: &mut Usb) -> Result<(), String> {
        let mut errors = Vec::new();
        for id in self.owned.clone() {
            if let Err(e) = self.restore_channel(&id, usb) {
                errors.push(e)
            }
        }
        if errors.is_empty() {
            self.recovery = Recovery {
                version: 1,
                owner: std::process::id(),
                ..Default::default()
            };
            let _ = std::fs::remove_file(file("recovery.json"));
            self.last_hydro = None;
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
    pub fn shutdown(&mut self, usb: &mut Usb) -> Result<(), String> {
        self.test = None;
        if !self.persistent_errors.is_empty() {
            recover(usb)?;
            self.persistent_errors.clear();
        }
        self.restore(usb)?;
        if let Some(child) = &mut self.guard {
            std::fs::write(file("guard-clean"), std::process::id().to_string())
                .map_err(|e| e.to_string())?;
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            if child.try_wait().map_err(|e| e.to_string())?.is_none() {
                return Err("Aguardando encerramento do supervisor".into());
            }
            self.guard = None;
        }
        self.stopping = true;
        Ok(())
    }
}
fn demand(
    channel: &Channel,
    policy: &Policy,
    sensors: &[Sensor],
    test: Option<f64>,
) -> Result<f64, String> {
    let valid_domain = if channel.id.starts_with("hydro.") {
        sensors.iter().any(|s| s.id == "hydro.liquid")
    } else if channel.id.starts_with("gpu.") {
        sensors.iter().any(|s| s.id == "gpu.1")
    } else {
        sensors
            .iter()
            .any(|s| s.id == "cpu.package" || s.id == "board.cpu")
    };
    if !valid_domain {
        return Err("Sensor de proteção do dispositivo indisponível".into());
    }
    let relevant: Vec<_> = sensors
        .iter()
        .filter(|s| {
            s.id.starts_with("cpu.")
                || s.id == "board.cpu"
                || s.id.starts_with("gpu.")
                || s.id == "hydro.liquid"
        })
        .collect();
    if relevant.iter().any(|s| s.value >= s.critical) {
        return Ok(100.);
    }
    if let Some(v) = test {
        return Ok(v.clamp(channel.minimum, channel.maximum));
    }
    if policy.mode == "fixed" {
        return Ok(policy.fixed.clamp(channel.minimum, channel.maximum));
    }
    let source = if policy.source == "recommended" {
        if channel.id.starts_with("hydro.") {
            "hydro.liquid"
        } else if channel.id.starts_with("gpu.") {
            "gpu.1"
        } else {
            "demand"
        }
    } else {
        &policy.source
    };
    if source == "demand" {
        let cpu = sensors
            .iter()
            .find(|s| s.id == "cpu.package")
            .or_else(|| sensors.iter().find(|s| s.id == "board.cpu"))
            .ok_or("Sensor CPU indisponível")?;
        let gpu = sensors
            .iter()
            .find(|s| s.id == "gpu.1")
            .ok_or("Sensor GPU indisponível")?;
        let custom = &policy.points;
        let cp = curve("cpu");
        let gp = curve("gpu");
        return Ok(
            interpolate(if policy.mode == "curve" { custom } else { &cp }, cpu.value)
                .max(interpolate(
                    if policy.mode == "curve" { custom } else { &gp },
                    gpu.value,
                ))
                .clamp(channel.minimum, channel.maximum),
        );
    }
    let sensor = sensors
        .iter()
        .find(|s| s.id == source)
        .ok_or("Sensor selecionado indisponível")?;
    let points = if policy.mode == "curve" {
        policy.points.clone()
    } else {
        curve(if source == "hydro.liquid" {
            "liquid"
        } else if source.starts_with("gpu.") {
            "gpu"
        } else {
            "cpu"
        })
    };
    Ok(interpolate(&points, sensor.value).clamp(channel.minimum, channel.maximum))
}
pub fn recover(usb: &mut Usb) -> Result<(), String> {
    let path = file("recovery.json");
    if !path.exists() {
        return Ok(());
    }
    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
    let saved: Recovery = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if saved.version != 1 {
        return Err("Versão de recuperação inválida".into());
    }
    let mut errors = Vec::new();
    if let Some(board) = saved.board {
        match Board::discover().and_then(|b| {
            for index in &saved.board_channels {
                b.restore_channel(&board, *index)?;
            }
            Ok(())
        }) {
            Ok(()) => {}
            Err(e) => errors.push(e),
        }
    }
    if !saved.gpu.is_empty() {
        match Gpu::discover() {
            Ok(gpu) if gpu.identity == saved.gpu_identity => {
                for id in saved.gpu {
                    if let Err(e) = gpu.set(id, None) {
                        errors.push(e)
                    }
                }
            }
            _ => errors.push("GPU não encontrada para restauração".into()),
        }
    }
    if saved.hydro {
        if let Err(e) = usb.cooling_apply(&[balanced_hydro(), balanced_hydro()], 1) {
            errors.push(e)
        }
    }
    if errors.is_empty() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
pub fn guard_main(parent: u32) {
    let handle = unsafe { OpenProcess(0x00100000, 0, parent) };
    if handle == 0 {
        return;
    }
    if std::fs::write(file("guard-ready"), parent.to_string()).is_err() {
        unsafe {
            CloseHandle(handle);
        }
        return;
    }
    let mut last_poll = Instant::now();
    let mut grace = Instant::now();
    loop {
        let dead = unsafe { WaitForSingleObject(handle, 1000) } == 0;
        if std::fs::read_to_string(file("guard-clean"))
            .ok()
            .is_some_and(|s| s == parent.to_string())
        {
            break;
        }
        if last_poll.elapsed() > Duration::from_secs(8) {
            grace = Instant::now();
        }
        last_poll = Instant::now();
        let stamp = std::fs::read(file("heartbeat.json"))
            .ok()
            .and_then(|s| serde_json::from_slice::<u64>(&s).ok())
            .unwrap_or(0);
        if dead || now().saturating_sub(stamp) > 15 && grace.elapsed() > Duration::from_secs(15) {
            let record = std::fs::read(file("recovery.json"))
                .ok()
                .and_then(|s| serde_json::from_slice::<Recovery>(&s).ok());
            if record.as_ref().is_some_and(|r| r.owner != parent) {
                break;
            }
            let mut usb = Usb::default();
            if record.as_ref().is_some_and(|r| r.hydro) {
                usb.discover(&mut crate::Scan::default());
            }
            let mut result = Ok(());
            for _ in 0..3 {
                result = recover(&mut usb);
                if result.is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            let text = match result {
                Ok(()) => "Controle recuperado após interrupção do motor".into(),
                Err(e) => format!("Falha de recuperação: {e}"),
            };
            let _ = std::fs::write(file("guard-tripped"), text);
            break;
        }
    }
    unsafe {
        CloseHandle(handle);
    }
}
/// Process-level watchdog verification using an isolated empty recovery journal.
/// Only available in debug builds; no HID or PawnIO connection is opened.
pub fn guard_selftest() -> Result<Vec<String>, String> {
    if !cfg!(debug_assertions) {
        return Err("Autoteste disponível somente em desenvolvimento".into());
    }
    if file("recovery.json").exists() {
        return Err("O autoteste exige diretório sem recuperação de hardware".into());
    }
    std::fs::create_dir_all(directory()).map_err(|e| e.to_string())?;
    let mut results = Vec::new();
    for mode in ["parent_exit", "heartbeat_timeout", "clean_exit"] {
        for name in ["guard-ready", "guard-tripped", "guard-clean"] {
            let _ = std::fs::remove_file(file(name));
        }
        let mut parent = Command::new(std::env::current_exe().unwrap())
            .args([
                "--guard-parent",
                if mode == "parent_exit" { "4" } else { "35" },
            ])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        save_json(
            "heartbeat.json",
            &if mode == "heartbeat_timeout" {
                now() - 40
            } else {
                now()
            },
        )?;
        let mut guard = Command::new(std::env::current_exe().unwrap())
            .args([
                "--cooling-guard",
                &parent.id().to_string(),
                "--guard-selftest-child",
            ])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        let start = Instant::now();
        while !file("guard-ready").exists() && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        if mode == "clean_exit" {
            std::fs::write(file("guard-clean"), parent.id().to_string())
                .map_err(|e| e.to_string())?;
        }
        let start = Instant::now();
        while guard.try_wait().map_err(|e| e.to_string())?.is_none()
            && start.elapsed() < Duration::from_secs(22)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        let exited = guard.try_wait().map_err(|e| e.to_string())?.is_some();
        let _ = parent.kill();
        let _ = parent.wait();
        if !exited {
            let _ = guard.kill();
            let _ = guard.wait();
            return Err(format!("Supervisor não encerrou em {mode}"));
        }
        let tripped = file("guard-tripped").exists();
        if tripped != (mode != "clean_exit") {
            return Err(format!("Estado incorreto em {mode}"));
        }
        results.push(mode.into());
    }
    for name in [
        "guard-ready",
        "guard-tripped",
        "guard-clean",
        "heartbeat.json",
    ] {
        let _ = std::fs::remove_file(file(name));
    }
    let _ = std::fs::remove_dir(directory());
    Ok(results)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interpolation_and_limits() {
        let p = curve("cpu");
        assert_eq!(interpolate(&p, -10.), 35.);
        assert_eq!(interpolate(&p, 120.), 100.);
        assert_eq!(interpolate(&p, 40.), 40.);
    }
    #[test]
    fn invalid_curves_rejected() {
        let mut c = Config::default();
        let mut p = Policy {
            mode: "curve".into(),
            points: vec![
                Point {
                    temperature: 60.,
                    duty: 70.,
                },
                Point {
                    temperature: 40.,
                    duty: 90.,
                },
            ],
            ..Default::default()
        };
        c.channels.insert("hydro.0".into(), p.clone());
        assert!(validate(&c).is_err());
        p.points[0].temperature = 30.;
        p.points[1].duty = 60.;
        c.channels.insert("hydro.0".into(), p);
        assert!(validate(&c).is_err());
    }
    #[test]
    fn absent_sensor_never_means_zero() {
        let c = Channel {
            id: "board.1".into(),
            minimum: 30.,
            maximum: 100.,
            ..Default::default()
        };
        assert!(demand(&c, &Policy::default(), &[], None).is_err());
    }
    #[test]
    fn critical_overrides_fixed_or_test() {
        let c = Channel {
            id: "gpu.1".into(),
            minimum: 30.,
            maximum: 100.,
            ..Default::default()
        };
        let s = Sensor {
            id: "gpu.1".into(),
            value: 90.,
            critical: 85.,
            ..Default::default()
        };
        assert_eq!(
            demand(
                &c,
                &Policy {
                    mode: "fixed".into(),
                    fixed: 30.,
                    ..Default::default()
                },
                &[s],
                Some(70.)
            )
            .unwrap(),
            100.
        );
    }
}
