//! Enviar localização (0.1.14): a posição atual vem do serviço de localização do Windows (Wi-Fi, GPS ou IP,
//! conforme o aparelho) e só sai do computador quando a pessoa envia a mensagem. Nada fica gravado além dela.

use crate::Core;
use crate::ipc::engine;
use serde::Serialize;
use specta::Type;
use tauri::State;

/// Posição atual, em graus, com a precisão estimada em metros.
#[derive(Debug, Clone, Serialize, Type)]
pub struct CurrentLocation {
    pub lat: f64,
    pub lng: f64,
    pub accuracy_m: f64,
}

#[cfg(windows)]
fn locate() -> Result<CurrentLocation, String> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator, PositionAccuracy};
    let denied = || {
        "A localização do Windows está desligada para este app. Ative em Configurações › Privacidade › Localização."
            .to_owned()
    };
    let access = Geolocator::RequestAccessAsync()
        .and_then(|a| a.join())
        .map_err(|_| denied())?;
    if access != GeolocationAccessStatus::Allowed {
        return Err(denied());
    }
    let g = Geolocator::new().map_err(|e| e.to_string())?;
    let _ = g.SetDesiredAccuracy(PositionAccuracy::High);
    let pos = g
        .GetGeopositionAsync()
        .and_then(|a| a.join())
        .map_err(|_| "Não foi possível descobrir a localização agora. Tente de novo.".to_owned())?;
    let c = pos.Coordinate().map_err(|e| e.to_string())?;
    let p = c
        .Point()
        .and_then(|p| p.Position())
        .map_err(|e| e.to_string())?;
    Ok(CurrentLocation {
        lat: p.Latitude,
        lng: p.Longitude,
        accuracy_m: c.Accuracy().unwrap_or(0.0),
    })
}

#[cfg(not(windows))]
fn locate() -> Result<CurrentLocation, String> {
    Err("localização indisponível neste sistema".into())
}

/// Pergunta a posição atual ao Windows (pode levar alguns segundos).
#[tauri::command]
#[specta::specta]
pub(crate) async fn current_location() -> Result<CurrentLocation, String> {
    tauri::async_runtime::spawn_blocking(locate)
        .await
        .map_err(|e| e.to_string())?
}

/// Texto opcional limpo: sem espaços nas pontas, vazio vira nada, até 200 caracteres.
fn clean(t: Option<String>) -> Option<String> {
    t.map(|t| t.trim().chars().take(200).collect::<String>())
        .filter(|t| !t.is_empty())
}

/// Envia uma localização fixa para a conversa.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_location(
    core: State<'_, Core>,
    chat: String,
    lat: f64,
    lng: f64,
    name: Option<String>,
    address: Option<String>,
) -> Result<String, String> {
    ponte_core_domain::Jid::parse(&chat).map_err(|_| "conversa inválida".to_owned())?;
    let (lat_e6, lng_e6) =
        ponte_core_domain::card::degrees_e6(lat, lng).ok_or("coordenadas inválidas")?;
    let card = ponte_core_domain::card::LocationCard {
        lat_e6,
        lng_e6,
        name: clean(name),
        address: clean(address),
        live: false,
    };
    engine(&core)
        .await?
        .send_location(&chat, &card)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn clean_trims_and_drops_empty() {
        assert_eq!(clean(Some("  Casa  ".into())), Some("Casa".into()));
        assert_eq!(clean(Some("   ".into())), None);
        assert_eq!(clean(None), None);
        assert_eq!(clean(Some("x".repeat(300))).map(|t| t.len()), Some(200));
    }
}
