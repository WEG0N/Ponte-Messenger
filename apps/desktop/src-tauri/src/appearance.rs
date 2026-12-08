//! Aparência (paleta e tema). Fica num arquivo próprio, fora do `app.db`, para sobreviver à desvinculação
//! (que apaga a conta, não as preferências do computador). Não contém dados pessoais.
//!
//! `PONTE_APPEARANCE=paleta:tema` (por exemplo `salvia:dark`) força a aparência na inicialização; serve para
//! as capturas de tela de revisão visual.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const FILE: &str = "appearance.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    /// Padrão.
    #[default]
    Salvia,
    Floresta,
    Esmeralda,
    /// As cores do app oficial (0.1.13, a pedido do usuário).
    Classico,
    Oceano,
    Ametista,
    Terracota,
    Grafite,
    Rose,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    /// Segue o tema claro/escuro do Windows.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Appearance {
    pub palette: Palette,
    pub theme: ThemeMode,
}

fn from_env() -> Option<Appearance> {
    let v = std::env::var("PONTE_APPEARANCE").ok()?;
    let (p, t) = v.split_once(':').unwrap_or((v.as_str(), "system"));
    let palette = serde_json::from_value(serde_json::Value::String(p.to_owned())).ok()?;
    let theme = serde_json::from_value(serde_json::Value::String(t.to_owned())).ok()?;
    Some(Appearance { palette, theme })
}

/// Aparência salva (ou a padrão, se o arquivo não existe ou está ilegível).
pub fn load(dir: &Path) -> Appearance {
    from_env().unwrap_or_else(|| {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    })
}

/// A aparência já foi escolhida (na primeira abertura o app mostra a tela de boas-vindas com a escolha).
pub fn chosen(dir: &Path) -> bool {
    from_env().is_some() || dir.join(FILE).exists()
}

pub fn save(dir: &Path, a: Appearance) -> std::io::Result<()> {
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&a).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_tolerates_garbage() {
        let dir = std::env::temp_dir().join(format!("ponte-appearance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(&dir), Appearance::default());
        assert!(!chosen(&dir));
        let a = Appearance {
            palette: Palette::Esmeralda,
            theme: ThemeMode::Dark,
        };
        save(&dir, a).unwrap();
        assert!(chosen(&dir));
        assert_eq!(load(&dir), a);
        std::fs::write(dir.join(FILE), b"{lixo").unwrap();
        assert_eq!(load(&dir), Appearance::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
