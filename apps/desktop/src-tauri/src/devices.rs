//! Dispositivos das chamadas (J05): microfone, alto-falante e câmera preferidos. Ficam num arquivo próprio,
//! como a aparência: são do computador, não da conta. Guarda só os identificadores do Windows dos dispositivos.
//! Um dispositivo escolhido que foi desconectado cai no padrão do Windows na próxima chamada.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::Core;

pub const FILE: &str = "call-devices.json";

/// Os dispositivos escolhidos; `None` = o padrão do Windows (ou a primeira câmera).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DevicePrefs {
    pub mic: Option<String>,
    pub speaker: Option<String>,
    pub camera: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct DeviceOption {
    pub id: String,
    pub name: String,
}

/// O que há neste computador e o que está escolhido.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CallDevices {
    pub mics: Vec<DeviceOption>,
    pub speakers: Vec<DeviceOption>,
    pub cameras: Vec<DeviceOption>,
    pub chosen: DevicePrefs,
}

/// Preferência salva (ou a padrão, se o arquivo não existe ou está ilegível).
pub fn load(dir: &Path) -> DevicePrefs {
    std::fs::read(dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, p: &DevicePrefs) -> std::io::Result<()> {
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(p).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, dir.join(FILE))
}

/// A escolha de áudio no formato do motor de áudio.
pub fn audio_choice(p: &DevicePrefs) -> ponte_audio::DeviceChoice {
    ponte_audio::DeviceChoice {
        input: p.mic.clone(),
        output: p.speaker.clone(),
    }
}

fn options(list: impl IntoIterator<Item = (String, String)>) -> Vec<DeviceOption> {
    list.into_iter()
        .map(|(id, name)| DeviceOption { id, name })
        .collect()
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn call_devices(core: State<'_, Core>) -> Result<CallDevices, String> {
    let chosen = load(&core.dir);
    // Enumerar toca os drivers (pode demorar): fora da linha principal.
    let (mics, speakers, cameras) = tauri::async_runtime::spawn_blocking(|| {
        let (i, o) = ponte_audio::devices();
        let cams = ponte_video::camera::list();
        (
            options(i.into_iter().map(|d| (d.id, d.name))),
            options(o.into_iter().map(|d| (d.id, d.name))),
            options(cams.into_iter().map(|c| (c.id, c.name))),
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(CallDevices {
        mics,
        speakers,
        cameras,
        chosen,
    })
}

/// Vale na hora: numa chamada em andamento, o microfone e o alto-falante trocam sem desligar, e a câmera
/// também, se estiver ligada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_call_devices(
    app: tauri::AppHandle,
    core: State<'_, Core>,
    prefs: DevicePrefs,
) -> Result<(), String> {
    let clean = |v: Option<String>| v.filter(|s| !s.is_empty() && s.len() <= 1024);
    let prefs = DevicePrefs {
        mic: clean(prefs.mic),
        speaker: clean(prefs.speaker),
        camera: clean(prefs.camera),
    };
    save(&core.dir, &prefs).map_err(|e| e.to_string())?;
    crate::calls::switch_devices(&app, &core, &prefs).await;
    Ok(())
}

/// Toca um tom curto no alto-falante escolhido, pelo mesmo caminho do som das chamadas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_speaker(core: State<'_, Core>) -> Result<(), String> {
    if crate::calls::in_call() {
        return Err("termine a chamada para testar o som".into());
    }
    let choice = audio_choice(&load(&core.dir));
    tauri::async_runtime::spawn_blocking(move || ponte_audio::test_speaker(&choice))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Escuta o microfone escolhido por 3 s e devolve o maior nível captado (0 a 100).
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_mic(core: State<'_, Core>) -> Result<u32, String> {
    if crate::calls::in_call() {
        return Err("termine a chamada para testar o som".into());
    }
    let choice = audio_choice(&load(&core.dir));
    tauri::async_runtime::spawn_blocking(move || ponte_audio::test_mic(&choice, 3))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_tolerates_garbage() {
        let dir = std::env::temp_dir().join(format!("ponte-devices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(&dir), DevicePrefs::default());
        let p = DevicePrefs {
            mic: Some("{0.0.1.00000000}.{abc}".into()),
            speaker: None,
            camera: Some(r"\\?\usb#vid_0000".into()),
        };
        save(&dir, &p).unwrap();
        assert_eq!(load(&dir), p);
        assert_eq!(
            audio_choice(&p).input.as_deref(),
            Some("{0.0.1.00000000}.{abc}")
        );
        assert_eq!(audio_choice(&p).output, None);
        std::fs::write(dir.join(FILE), b"{nao e json").unwrap();
        assert_eq!(load(&dir), DevicePrefs::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
