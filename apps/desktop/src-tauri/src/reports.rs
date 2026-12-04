//! Arquivos que o usuário leva para fora do app: a conversa exportada e o "Relatar problema". Tudo vai para a pasta
//! Downloads e o Explorador abre com o arquivo selecionado. Nada é enviado a lugar nenhum: o usuário decide.
//!
//! Queda: o gancho de pânico grava um relatório (passado pelo mesmo filtro de dados pessoais dos registros) na pasta da
//! conta; na próxima abertura a interface oferece relatar.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager as _, State};

use crate::Core;

const CRASH_FILE: &str = "queda.txt";

/// Nome de arquivo seguro no Windows (sem caracteres proibidos nem nomes reservados), até 100 caracteres.
pub fn safe_file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let clean: String = clean.chars().take(100).collect();
    let clean = clean.trim_end_matches(['.', ' ']).to_owned();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4);
    if clean.is_empty() || reserved {
        format!("Ponte {clean}")
    } else {
        clean
    }
}

/// Caminho livre em `dir` para `name` (acrescenta " (2)", " (3)"… antes da extensão).
fn unique(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = name.rsplit_once('.').map_or((name, ""), |(s, e)| (s, e));
    (2..1000)
        .map(|n| {
            dir.join(if ext.is_empty() {
                format!("{stem} ({n})")
            } else {
                format!("{stem} ({n}).{ext}")
            })
        })
        .find(|p| !p.exists())
        .unwrap_or(first)
}

fn reveal(p: &Path) {
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", p.display()))
        .spawn();
}

/// Grava um texto (conversa exportada) na pasta Downloads e mostra no Explorador. Devolve o caminho.
#[tauri::command]
#[specta::specta]
pub(crate) async fn save_text_download(
    app: AppHandle,
    name: String,
    text: String,
) -> Result<String, String> {
    if text.len() > 200 * 1024 * 1024 {
        return Err("arquivo grande demais".into());
    }
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let path = unique(&dir, &safe_file_name(&name));
    tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
        // BOM: o Bloco de Notas e o Excel abrem acentos e emojis certo.
        let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        f.write_all(b"\xEF\xBB\xBF").map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(path)
    })
    .await
    .map_err(|e| e.to_string())?
    .inspect(|p| reveal(p))
    .map(|p| p.display().to_string())
}

/// Instala o gancho de pânico: o relatório vai para `dir/queda.txt` (sem dados pessoais) antes de o app fechar.
pub fn install_crash_hook(dir: &Path) {
    let file = dir.join(CRASH_FILE);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!(
            "Ponte Messenger {}\n{}\nquando: {}\n\n{info}\n\n{bt}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            ponte_wa_adapter::now_ms()
        );
        let _ = std::fs::write(&file, ponte_telemetry::redact(&text).as_bytes());
        previous(info);
    }));
}

/// O app caiu na última vez (há um relatório de queda guardado).
#[tauri::command]
#[specta::specta]
pub(crate) fn crash_pending(core: State<'_, Core>) -> bool {
    core.dir.join(CRASH_FILE).exists()
}

/// Descarta o relatório de queda guardado.
#[tauri::command]
#[specta::specta]
pub(crate) fn dismiss_crash(core: State<'_, Core>) {
    let _ = std::fs::remove_file(core.dir.join(CRASH_FILE));
}

/// Monta o pacote do "Relatar problema" em Downloads: os registros do app (que não guardam conteúdo, nomes nem
/// números), o relatório de queda se houver, a versão e o Windows, e o que a pessoa escreveu. Mostra no Explorador.
#[tauri::command]
#[specta::specta]
pub(crate) async fn problem_report(
    app: AppHandle,
    core: State<'_, Core>,
    description: String,
) -> Result<String, String> {
    let dir = core.dir.clone();
    let downloads = app.path().download_dir().map_err(|e| e.to_string())?;
    let engine = format!("{:?}", core.engine_kind);
    let stamp = ponte_wa_adapter::now_ms();
    let out = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
        let path = unique(&downloads, &format!("Ponte - relatório de problema {stamp}.zip"));
        let f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let info = format!(
            "Ponte Messenger {}\nWindows: {}\nMotor: {engine}\n\nO que aconteceu (escrito por quem relatou):\n{}\n",
            env!("CARGO_PKG_VERSION"),
            windows_version(),
            ponte_telemetry::redact(description.trim())
        );
        zip.start_file("sobre.txt", opts).map_err(|e| e.to_string())?;
        zip.write_all(info.as_bytes()).map_err(|e| e.to_string())?;
        if let Ok(t) = std::fs::read(dir.join(CRASH_FILE)) {
            zip.start_file(CRASH_FILE, opts).map_err(|e| e.to_string())?;
            zip.write_all(&t).map_err(|e| e.to_string())?;
        }
        // Os 5 registros mais novos (um por dia), já filtrados ao serem gravados; filtrados de novo por garantia.
        let mut logs: Vec<PathBuf> = std::fs::read_dir(dir.join("logs"))
            .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect())
            .unwrap_or_default();
        logs.sort();
        for p in logs.iter().rev().take(5) {
            let Ok(text) = std::fs::read_to_string(p) else { continue };
            let name = format!("registros/{}", p.file_name().unwrap_or_default().to_string_lossy());
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(ponte_telemetry::redact(&text).as_bytes()).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(path)
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = std::fs::remove_file(core.dir.join(CRASH_FILE));
    reveal(&out);
    Ok(out.display().to_string())
}

/// Versão do Windows (para saber em que sistema o problema aconteceu).
fn windows_version() -> String {
    std::process::Command::new("cmd")
        .args(["/c", "ver"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "desconhecida".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe_on_windows() {
        assert_eq!(
            safe_file_name("Conversa com Ana: <oi>?.txt"),
            "Conversa com Ana oi .txt"
        );
        assert_eq!(safe_file_name("con"), "Ponte con");
        assert_eq!(safe_file_name("COM1.txt"), "Ponte COM1.txt");
        assert_eq!(safe_file_name("   "), "Ponte ");
        assert!(safe_file_name(&"a".repeat(300)).chars().count() <= 100);
    }

    #[test]
    fn unique_names_do_not_overwrite() {
        let dir = std::env::temp_dir().join(format!("ponte-unique-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x.txt"), "1").unwrap();
        assert_eq!(unique(&dir, "x.txt").file_name().unwrap(), "x (2).txt");
        assert_eq!(unique(&dir, "y.txt").file_name().unwrap(), "y.txt");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
