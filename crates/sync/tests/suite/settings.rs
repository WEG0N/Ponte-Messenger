//! Preferências da conta no banco local (Fase 11): guardar, trocar e ler.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_sync::{account_setting, set_account_setting};

#[test]
fn saves_and_replaces_account_settings() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    assert_eq!(account_setting(&mut c, "default_timer").unwrap(), None);
    set_account_setting(&mut c, "default_timer", "86400").unwrap();
    set_account_setting(&mut c, "default_timer", "604800").unwrap();
    set_account_setting(&mut c, "link_previews_off", "1").unwrap();
    assert_eq!(
        account_setting(&mut c, "default_timer").unwrap().as_deref(),
        Some("604800")
    );
    assert_eq!(
        account_setting(&mut c, "link_previews_off")
            .unwrap()
            .as_deref(),
        Some("1")
    );
    // Não se mistura com as outras chaves de `meta`.
    assert_eq!(account_setting(&mut c, "schema").unwrap(), None);
}
