//! Menu da bandeja: o estado da conexão (só leitura), "Não perturbe por 1 hora" (ou desligar), "Marcar tudo como
//! lido", o modo apresentação (0.1.14), mostrar a janela e sair. Os textos seguem o idioma da interface e o estado atual.

use std::sync::Mutex;

use ponte_core_domain::ConnectionState;
use ponte_wa_adapter::now_ms;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Manager, Wry};
use tauri_specta::Event as _;

use crate::Core;

/// Os itens que mudam de texto.
pub struct TrayItems {
    status: MenuItem<Wry>,
    dnd: MenuItem<Wry>,
    read_all: MenuItem<Wry>,
    present: MenuItem<Wry>,
    show: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// O último estado da conexão, para o texto do menu.
static CONNECTION: Mutex<Option<ConnectionState>> = Mutex::new(None);

const HOUR_MS: i64 = 3_600_000;

/// Texto do estado da conexão no menu.
pub fn status_text(s: Option<&ConnectionState>, english: bool) -> &'static str {
    match (s, english) {
        (Some(ConnectionState::Connected), false) => "Conectado",
        (Some(ConnectionState::Connected), true) => "Connected",
        (Some(ConnectionState::Connecting) | None, false) => "Conectando…",
        (Some(ConnectionState::Connecting) | None, true) => "Connecting…",
        (Some(ConnectionState::Disconnected { .. }), false) => "Sem conexão, tentando de novo",
        (Some(ConnectionState::Disconnected { .. }), true) => "Offline, retrying",
        (Some(ConnectionState::NotLinked | ConnectionState::Pairing), false) => {
            "Nenhuma conta vinculada"
        }
        (Some(ConnectionState::NotLinked | ConnectionState::Pairing), true) => "No account linked",
        (Some(_), false) => "Desconectado",
        (Some(_), true) => "Disconnected",
    }
}

/// O instante em que o "Não perturbe" do menu termina: ligado (à mão) desliga; desligado liga por 1 hora.
pub fn toggled_dnd(dnd_until_ms: f64, now_ms: i64) -> f64 {
    let on = dnd_until_ms < 0.0 || dnd_until_ms > now_ms as f64;
    if on { 0.0 } else { (now_ms + HOUR_MS) as f64 }
}

pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let items = TrayItems {
        status: MenuItem::with_id(app, "status", "Conectando…", false, None::<&str>)?,
        dnd: MenuItem::with_id(app, "dnd", "Não perturbe por 1 hora", true, None::<&str>)?,
        read_all: MenuItem::with_id(app, "read_all", "Marcar tudo como lido", true, None::<&str>)?,
        present: MenuItem::with_id(
            app,
            "present",
            "Ligar o modo apresentação",
            true,
            None::<&str>,
        )?,
        show: MenuItem::with_id(app, "show", "Mostrar o Ponte Messenger", true, None::<&str>)?,
        quit: MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?,
    };
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &items.status,
            &sep1,
            &items.dnd,
            &items.read_all,
            &items.present,
            &sep2,
            &items.show,
            &items.quit,
        ],
    )?;
    app.manage(items);
    refresh(app);
    Ok(menu)
}

/// Um item do menu foi escolhido.
pub fn on_event(app: &AppHandle, id: &str) {
    match id {
        "show" => crate::open_window(app),
        "quit" => app.exit(0),
        "dnd" => toggle_dnd(app),
        "present" => crate::presentation::set_manual(app, !crate::presentation::manual()),
        "read_all" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { mark_all_read(&app).await });
        }
        _ => {}
    }
}

/// A conexão mudou: atualiza o texto do estado.
pub fn set_connection(app: &AppHandle, s: &ConnectionState) {
    *CONNECTION.lock().unwrap_or_else(|p| p.into_inner()) = Some(s.clone());
    refresh(app);
}

/// Reescreve os textos (idioma, conexão e "Não perturbe" atuais).
pub fn refresh(app: &AppHandle) {
    let Some(items) = app.try_state::<TrayItems>() else {
        return;
    };
    let en = crate::ui_lang::english();
    let conn = CONNECTION.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let _ = items.status.set_text(status_text(conn.as_ref(), en));
    let core = app.state::<Core>();
    let p = crate::prefs::load(&core.dir);
    let on = crate::prefs::dnd_active(&p, now_ms());
    let dnd = match (on, en) {
        (true, false) => "Desligar o Não perturbe",
        (true, true) => "Turn off Do not disturb",
        (false, false) => "Não perturbe por 1 hora",
        (false, true) => "Do not disturb for 1 hour",
    };
    let _ = items.dnd.set_text(dnd);
    let _ = items.read_all.set_text(if en {
        "Mark all as read"
    } else {
        "Marcar tudo como lido"
    });
    let _ = items
        .present
        .set_text(match (crate::presentation::manual(), en) {
            (true, false) => "Desligar o modo apresentação",
            (true, true) => "Turn off presentation mode",
            (false, false) => "Ligar o modo apresentação",
            (false, true) => "Turn on presentation mode",
        });
    let _ = items.show.set_text(if en {
        "Show Ponte Messenger"
    } else {
        "Mostrar o Ponte Messenger"
    });
    let _ = items.quit.set_text(if en { "Quit" } else { "Sair" });
}

fn toggle_dnd(app: &AppHandle) {
    let core = app.state::<Core>();
    let mut p = crate::prefs::load(&core.dir);
    p.dnd_until_ms = toggled_dnd(p.dnd_until_ms, now_ms());
    if let Err(e) = crate::prefs::save(&core.dir, &p) {
        tracing::warn!(erro = %e, "não perturbe pela bandeja não salvou");
        return;
    }
    let _ = crate::prefs::PreferencesEvent(p).emit(app);
    refresh(app);
}

/// Marca como lidas todas as conversas com não lidas (as confirmações vão como ao abrir cada uma).
async fn mark_all_read(app: &AppHandle) {
    let core = app.state::<Core>();
    let list = crate::ipc::with_db(&core, |c| {
        ponte_sync::list_chats(c, ponte_sync::ChatFilter::Unread, None)
    })
    .await;
    let Ok(list) = list else { return };
    for chat in list.chats {
        if let Err(e) = crate::ipc::mark_chat_read(app.clone(), app.state::<Core>(), chat.jid).await
        {
            tracing::warn!(erro = %e, "marcar tudo como lido parou");
            break;
        }
    }
    crate::update_badge(app).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dnd_toggles_between_off_and_one_hour() {
        let now = 1_000_000;
        assert_eq!(toggled_dnd(0.0, now), (now + HOUR_MS) as f64);
        // Já terminou: liga de novo.
        assert_eq!(toggled_dnd((now - 1) as f64, now), (now + HOUR_MS) as f64);
        // Ligado (até um horário ou até desligar): desliga.
        assert_eq!(toggled_dnd((now + 5) as f64, now), 0.0);
        assert_eq!(toggled_dnd(-1.0, now), 0.0);
    }

    #[test]
    fn status_text_in_both_languages() {
        let c = ConnectionState::Connected;
        assert_eq!(status_text(Some(&c), false), "Conectado");
        assert_eq!(status_text(Some(&c), true), "Connected");
        let d = ConnectionState::Disconnected {
            retry_in_secs: Some(3),
        };
        assert_eq!(
            status_text(Some(&d), false),
            "Sem conexão, tentando de novo"
        );
        assert_eq!(status_text(None, true), "Connecting…");
    }
}
