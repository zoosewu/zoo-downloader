//! The network adapter downloads (and site modules) leave from: the user picks one by name in
//! the settings, or none for the system's choice. Its address is looked up again every few
//! seconds, so a new address (DHCP) is followed, and a missing adapter fails downloads instead
//! of sending them out through another one (docs/architecture/features-2026-12.md, C).

use crate::commands::settings::SettingsState;
use crate::downloads::Downloads;
use std::net::IpAddr;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use ts_rs::TS;
use zoo_core::connection::Bind;

const CHECK_EVERY: Duration = Duration::from_secs(5);

/// A network adapter, as the settings list it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub name: String,
    pub addresses: Vec<String>,
}

/// Adapters with an address, loopback left out, in the system's order.
fn adapters() -> Vec<Adapter> {
    let mut all: Vec<Adapter> = Vec::new();
    for iface in if_addrs::get_if_addrs().unwrap_or_default() {
        if iface.is_loopback() || iface.is_link_local() {
            continue;
        }
        let address = iface.ip().to_string();
        match all.iter_mut().find(|a| a.name == iface.name) {
            Some(a) => a.addresses.push(address),
            None => all.push(Adapter { name: iface.name.clone(), addresses: vec![address] }),
        }
    }
    all
}

/// Where connections leave from for adapter `name` (empty: the system's choice), given what
/// the system has now. IPv4 first: most sites are reached over it, and a connection can only
/// leave from an address of the destination's family.
fn bind_for(name: &str, now: &[(String, IpAddr)]) -> Bind {
    if name.is_empty() {
        return Bind::Any;
    }
    let mine: Vec<IpAddr> = now.iter().filter(|(n, _)| n == name).map(|(_, ip)| *ip).collect();
    match mine.iter().find(|ip| ip.is_ipv4()).or(mine.first()) {
        Some(ip) => Bind::Address(*ip),
        None => Bind::Missing(name.to_string()),
    }
}

fn current() -> Vec<(String, IpAddr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback() && !i.is_link_local())
        .map(|i| (i.name.clone(), i.ip()))
        .collect()
}

/// Apply the adapter in the settings now.
pub fn apply(downloads: &Downloads, adapter: &str) {
    let bind = bind_for(adapter, &current());
    if downloads.network.set(bind.clone()) {
        match bind {
            Bind::Missing(_) => log::warn!("the chosen network adapter is not available; downloads wait for it"),
            _ => log::info!("network adapter changed"),
        }
    }
}

/// Follow the chosen adapter's address while the app runs.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(CHECK_EVERY).await;
            let adapter = app.state::<SettingsState>().settings.lock().await.network_adapter.clone();
            if !adapter.is_empty() {
                apply(&app.state::<Downloads>(), &adapter);
            }
        }
    });
}

#[tauri::command]
pub async fn network_adapters() -> Vec<Adapter> {
    tokio::task::spawn_blocking(adapters).await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Vec<(String, IpAddr)> {
        vec![
            ("Wi-Fi".into(), "fd00::5".parse().unwrap()),
            ("Wi-Fi".into(), "192.168.1.5".parse().unwrap()),
            ("VPN".into(), "fd00::9".parse().unwrap()),
        ]
    }

    #[test]
    fn the_adapters_ipv4_address_comes_first() {
        assert_eq!(bind_for("Wi-Fi", &now()), Bind::Address("192.168.1.5".parse().unwrap()));
        assert_eq!(bind_for("VPN", &now()), Bind::Address("fd00::9".parse().unwrap()));
    }

    #[test]
    fn none_chosen_is_the_systems_choice_and_a_gone_one_is_missing() {
        assert_eq!(bind_for("", &now()), Bind::Any);
        assert_eq!(bind_for("Ethernet", &now()), Bind::Missing("Ethernet".into()));
    }

    #[test]
    fn adapters_serialize_in_camel_case() {
        let json = serde_json::to_value(Adapter { name: "Wi-Fi".into(), addresses: vec!["192.168.1.5".into()] }).unwrap();
        assert_eq!(json, serde_json::json!({ "name": "Wi-Fi", "addresses": ["192.168.1.5"] }));
    }
}
