//! Describes only controllers and outputs found by the active drivers.
use serde::Serialize;

#[derive(Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
    pub category: String,
    pub outputs: Vec<Output>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub id: String,
    pub key: String,
    pub name: String,
    pub enabled: bool,
    pub legacy_index: Option<usize>,
}
impl Device {
    pub fn windows(key: String, name: String) -> Self {
        Self {
            id: key.clone(),
            name,
            vendor: "Iluminação Dinâmica do Windows".into(),
            kind: "generic".into(),
            category: "other".into(),
            outputs: vec![Output {
                id: format!("{key}/rgb"),
                key,
                name: "Iluminação".into(),
                enabled: true,
                legacy_index: None,
            }],
        }
    }
}

pub fn describe(targets: &[String]) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for key in targets {
        if key.starts_with("windows:") {
            continue;
        }
        let parts: Vec<_> = key.split(" · ").collect();
        let root = parts[0];
        let bus = parts
            .iter()
            .find_map(|p| p.strip_prefix("barramento "))
            .unwrap_or("0");
        let (id, name, vendor, kind, category, role, label, enabled, legacy): (
            String,
            &str,
            &str,
            &str,
            &str,
            String,
            String,
            bool,
            Option<usize>,
        ) = if let Some(k) = crate::button_devices::KEYBOARDS.iter().find(|k| k.name == root) {
            (k.id.into(), root, "Corsair", "keyboard", "peripheral", "rgb".into(), "Iluminação".into(), k.pid == 0x1b2d, (k.pid == 0x1b2d).then_some(0))
        } else { match root {
            "K95 RGB Platinum" => (
                "corsair:k95-platinum".into(),
                root,
                "Corsair",
                "keyboard",
                "peripheral",
                "rgb".into(),
                "Iluminação".into(),
                true,
                Some(0),
            ),
            "Dark Core RGB Pro SE" => (
                "corsair:dark-core-pro-se".into(),
                root,
                "Corsair",
                "mouse",
                "peripheral",
                "rgb".into(),
                "Iluminação".into(),
                true,
                Some(1),
            ),
            "Dark Core RGB Pro" => (
                "corsair:dark-core-pro".into(), root, "Corsair", "mouse", "peripheral",
                "rgb".into(), "Iluminação".into(), false, None,
            ),
            "Virtuoso RGB Wireless SE" => (
                "corsair:virtuoso-se".into(),
                root,
                "Corsair",
                "headset",
                "peripheral",
                "rgb".into(),
                "Iluminação".into(),
                true,
                Some(2),
            ),
            "Vengeance RGB Pro" => {
                let address = parts.last().unwrap_or(&"RGB");
                (
                    format!("corsair:vengeance-pro:bus-{bus}"),
                    root,
                    "Corsair",
                    "ram",
                    "internal",
                    format!("module-{address}"),
                    format!("Módulo {address}"),
                    true,
                    Some(3),
                )
            }
            "MSI RTX 4070 Gaming X Trio" => (
                "msi:rtx4070-gaming-x-trio".into(),
                "GeForce RTX 4070 Gaming X Trio",
                "MSI",
                "gpu",
                "internal",
                "rgb".into(),
                "Iluminação".into(),
                true,
                Some(4),
            ),
            "H115i Platinum" => {
                let pump = parts.get(1) == Some(&"Bomba");
                (
                    "corsair:h115i-platinum".into(),
                    "H115i RGB Platinum",
                    "Corsair",
                    "cooler",
                    "internal",
                    if pump { "pump" } else { "fans" }.into(),
                    if pump {
                        "Iluminação da bomba"
                    } else {
                        "Canal RGB das ventoinhas"
                    }
                    .into(),
                    true,
                    Some(if pump { 5 } else { 9 }),
                )
            }
            "B450 AORUS M" => {
                let channel = parts.get(1).copied().unwrap_or("RGB + ARGB");
                let role = match channel {
                    "ARGB 1" => "argb-1",
                    "ARGB 2" => "argb-2",
                    "LEDs da placa e RGB" => "board-rgb",
                    _ => "all",
                };
                (
                    format!("gigabyte:b450-aorus-m:bus-{bus}"),
                    root,
                    "Gigabyte",
                    "board",
                    "internal",
                    role.into(),
                    channel.into(),
                    role == "all",
                    Some(6),
                )
            }
            "Gigabyte RGB Fusion" => {
                let channel = parts.last().unwrap_or(&"RGB");
                (
                    format!("gigabyte:rgb-fusion:bus-{bus}"),
                    "Controlador RGB Fusion",
                    "Gigabyte",
                    "board",
                    "internal",
                    channel.to_string(),
                    channel.to_string(),
                    true,
                    Some(6),
                )
            }
            _ => (
                format!("controller:{key}"),
                root,
                "",
                "generic",
                "other",
                "rgb".into(),
                "Iluminação".into(),
                true,
                None,
            ),
        }};
        let index = devices.iter().position(|d| d.id == id).unwrap_or_else(|| {
            devices.push(Device {
                id: id.clone(),
                name: name.into(),
                vendor: vendor.into(),
                kind: kind.into(),
                category: category.into(),
                outputs: vec![],
            });
            devices.len() - 1
        });
        let output = Output {
            id: format!("{id}/{role}"),
            key: key.clone(),
            name: label,
            enabled,
            legacy_index: legacy,
        };
        if !devices[index].outputs.iter().any(|o| o.id == output.id) {
            devices[index].outputs.push(output);
        }
    }
    devices
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_native_models_have_distinct_ids_and_require_explicit_control() {
        let targets: Vec<_> = crate::button_devices::KEYBOARDS.iter().map(|k| k.target.into()).chain(["Dark Core RGB Pro · USB".into()]).collect();
        let devices = describe(&targets);
        assert_eq!(devices.len(), targets.len());
        for d in &devices {
            assert_eq!(devices.iter().filter(|other| other.id == d.id).count(),1);
            assert_eq!(d.outputs[0].enabled, d.id == "corsair:k95-platinum");
        }
    }
    #[test]
    fn empty_detection_has_no_inventory() {
        assert!(describe(&[]).is_empty())
    }
    #[test]
    fn controllers_group_outputs_without_inventing_hardware() {
        let targets = vec![
            "H115i Platinum · Bomba".into(),
            "H115i Platinum · ML140 (par)".into(),
            "Vengeance RGB Pro · barramento 0 · 58".into(),
            "Vengeance RGB Pro · barramento 0 · 59".into(),
        ];
        let devices = describe(&targets);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].outputs.len(), 2);
        assert_eq!(devices[1].outputs.len(), 2);
        assert!(!devices
            .iter()
            .any(|d| d.kind == "gpu" || d.kind == "keyboard"));
    }
    #[test]
    fn transport_changes_keep_the_same_logical_id() {
        let a = describe(&["Dark Core RGB Pro SE · USB".into()]);
        let b = describe(&["Dark Core RGB Pro SE · Slipstream".into()]);
        assert_eq!(a[0].id, b[0].id);
        assert_eq!(a[0].outputs[0].id, b[0].outputs[0].id);
        assert_ne!(a[0].outputs[0].key, b[0].outputs[0].key);
    }
    #[test]
    fn board_aliases_belong_to_one_controller() {
        let d = describe(&[
            "B450 AORUS M · RGB + ARGB · barramento 0".into(),
            "B450 AORUS M · ARGB 1 · barramento 0".into(),
        ]);
        assert_eq!(d.len(), 1);
        assert!(d[0].outputs[0].enabled);
        assert!(!d[0].outputs[1].enabled);
    }
}
