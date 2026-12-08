//! "Adicionar à agenda" (0.1.14): gera um convite .ics com o compromisso achado na mensagem e o abre no app de
//! calendário padrão do Windows (Outlook, Calendário…), que mostra o evento para a pessoa conferir e salvar. O arquivo
//! fica na pasta temporária do Ponte e é apagado na próxima vez (o calendário já o importou).

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::Core;

/// "20261212T093000": data e hora locais sem fuso, como o calendário espera para horário "flutuante".
fn valid_stamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 15
        && b[8] == b'T'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 8 || c.is_ascii_digit())
}

/// Texto do iCalendar: barra, ponto e vírgula, vírgula e quebras de linha escapados; sem caracteres de controle.
fn esc(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            ';' => o.push_str("\\;"),
            ',' => o.push_str("\\,"),
            '\n' => o.push_str("\\n"),
            c if c.is_control() => {}
            c => o.push(c),
        }
    }
    o
}

/// Linhas com mais de 75 bytes continuam na seguinte, começando com espaço (RFC 5545), sem partir caracteres.
fn fold(line: &str) -> String {
    let mut o = String::new();
    let mut n = 0;
    for c in line.chars() {
        if n + c.len_utf8() > 75 {
            o.push_str("\r\n ");
            n = 1;
        }
        o.push(c);
        n += c.len_utf8();
    }
    o
}

/// Data e hora UTC ("20261208T153000Z") a partir de segundos desde 1970.
fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Algoritmo civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn ics(uid: &str, now_secs: u64, start: &str, end: &str, title: &str, details: &str) -> String {
    let lines = [
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".to_owned(),
        "PRODID:-//Ponte Messenger//Agenda//PT".to_owned(),
        "METHOD:PUBLISH".to_owned(),
        "BEGIN:VEVENT".to_owned(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{}", utc_stamp(now_secs)),
        format!("DTSTART:{start}"),
        format!("DTEND:{end}"),
        fold(&format!("SUMMARY:{}", esc(title))),
        fold(&format!("DESCRIPTION:{}", esc(details))),
        "END:VEVENT".to_owned(),
        "END:VCALENDAR".to_owned(),
    ];
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

/// Apaga convites de vezes anteriores (o calendário já os importou).
fn clean_old(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name();
            let n = n.to_string_lossy();
            if n.starts_with("agenda-") && n.ends_with(".ics") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Abre o compromisso no calendário do Windows. `start`/`end` em hora local ("AAAAMMDDTHHMMSS").
#[tauri::command]
#[specta::specta]
pub(crate) async fn add_to_calendar(
    core: State<'_, Core>,
    title: String,
    details: String,
    start: String,
    end: String,
) -> Result<(), String> {
    if !valid_stamp(&start) || !valid_stamp(&end) || end <= start {
        return Err("data inválida".into());
    }
    let title: String = title.trim().chars().take(120).collect();
    let details: String = details.chars().take(2000).collect();
    let dir = core.dir.join("tmp");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    clean_old(&dir);
    let n: u64 = rand::random();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let file = dir.join(format!("agenda-{n:016x}.ics"));
    let body = ics(
        &format!("{n:016x}@ponte"),
        now,
        &start,
        &end,
        &title,
        &details,
    );
    std::fs::write(&file, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, w};
        // SAFETY: chamada documentada; os textos vivem até ela voltar. O arquivo foi criado aqui, com nome fixo.
        let r = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(file.as_os_str()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if (r.0 as isize) <= 32 {
            return Err("nenhum app de calendário abriu o convite".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_valid_invite() {
        let s = ics(
            "x@ponte",
            1_765_207_800,
            "20261212T090000",
            "20261212T100000",
            "Reunião; sala 2, andar 3",
            "linha 1\nlinha 2",
        );
        assert!(s.contains("DTSTART:20261212T090000\r\n"));
        assert!(s.contains("SUMMARY:Reunião\\; sala 2\\, andar 3\r\n"));
        assert!(s.contains("DESCRIPTION:linha 1\\nlinha 2\r\n"));
        assert!(s.contains("DTSTAMP:20251208T153000Z"));
        assert!(s.ends_with("END:VCALENDAR\r\n"));
    }

    #[test]
    fn stamps_and_folding() {
        assert!(valid_stamp("20261212T090000"));
        assert!(!valid_stamp("2026-12-12T09:00"));
        assert!(!valid_stamp("20261212X090000"));
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(951_782_400), "20000229T000000Z");
        let long = fold(&"á".repeat(100));
        assert!(long.split("\r\n").all(|l| l.len() <= 75));
        assert_eq!(long.replace("\r\n ", ""), "á".repeat(100));
    }
}
