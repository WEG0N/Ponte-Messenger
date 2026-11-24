//! Tradução dos eventos do whatsapp-rust para o domínio do Ponte (camada anti-corrupção, ADR 0001).
//!
//! Função pura e testável sem rede: os eventos da biblioteca têm builders.
//! Nenhum dado pessoal (JID, push name, mensagem de logout) atravessa para o domínio nesta fase.

use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use whatsapp_rust::prelude::Event;

/// Resultado do mapeamento: novo estado de conexão (se mudou) e evento de domínio (se houver).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Mapped {
    pub state: Option<ConnectionState>,
    pub event: Option<DomainEvent>,
}

fn secs(d: std::time::Duration) -> u32 {
    u32::try_from(d.as_secs()).unwrap_or(u32::MAX)
}

pub(crate) fn map(ev: &Event) -> Mapped {
    let state = |s| Mapped {
        state: Some(s),
        event: None,
    };
    match ev {
        Event::PairingQrCode(qr) => Mapped {
            state: Some(ConnectionState::Pairing),
            event: Some(DomainEvent::PairingQr {
                code: PairingSecret::new(qr.code.clone()),
                valid_for_secs: secs(qr.timeout),
            }),
        },
        Event::PairingCode(pc) => Mapped {
            state: Some(ConnectionState::Pairing),
            event: Some(DomainEvent::PairingCode {
                code: PairingSecret::new(pc.code.clone()),
                valid_for_secs: secs(pc.timeout),
            }),
        },
        Event::PairingCodeError(e) => Mapped {
            state: None,
            event: Some(DomainEvent::PairingCodeFailed {
                retry_in_secs: e.backoff.map(secs),
            }),
        },
        Event::PairingQrCodesExhausted(_) => Mapped {
            state: Some(ConnectionState::NotLinked),
            event: Some(DomainEvent::PairingQrExhausted),
        },
        Event::PairSuccess(_) => Mapped {
            state: Some(ConnectionState::Connecting),
            event: Some(DomainEvent::PairingSucceeded),
        },
        Event::PairError(_) => state(ConnectionState::NotLinked),
        Event::Connected(_) => state(ConnectionState::Connected),
        // A biblioteca reconecta sozinha; o atraso exato não é informado.
        Event::Disconnected(_) | Event::ConnectFailure(_) => state(ConnectionState::Disconnected {
            retry_in_secs: None,
        }),
        Event::LoggedOut(_) => state(ConnectionState::LoggedOut),
        Event::StreamReplaced(_) => state(ConnectionState::Replaced),
        Event::ClientOutdated(_) => state(ConnectionState::ClientOutdated),
        Event::TemporaryBan(b) => state(ConnectionState::TemporarilyBanned {
            retry_in_secs: Some(secs(b.expire)),
        }),
        _ => Mapped::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use whatsapp_rust::types::events as ev;

    #[test]
    fn qr_and_pair_code_become_pairing_events_without_leaking_in_debug() {
        let m = map(&Event::PairingQrCode(
            ev::PairingQrCode::builder()
                .code("2@SEGREDO,abc".into())
                .timeout(Duration::from_secs(60))
                .build(),
        ));
        assert_eq!(m.state, Some(ConnectionState::Pairing));
        match &m.event {
            Some(DomainEvent::PairingQr {
                code,
                valid_for_secs,
            }) => {
                assert_eq!(code.expose(), "2@SEGREDO,abc");
                assert_eq!(*valid_for_secs, 60);
            }
            other => panic!("{other:?}"),
        }
        assert!(!format!("{m:?}").contains("SEGREDO"));

        let m = map(&Event::PairingCode(
            ev::PairingCode::builder()
                .code("ABCD1234".into())
                .timeout(Duration::from_secs(180))
                .build(),
        ));
        assert!(matches!(
            m.event,
            Some(DomainEvent::PairingCode {
                valid_for_secs: 180,
                ..
            })
        ));
    }

    #[test]
    fn lifecycle_events_map_to_states() {
        let cases: Vec<(Event, ConnectionState)> = vec![
            (
                Event::StreamReplaced(ev::StreamReplaced::builder().build()),
                ConnectionState::Replaced,
            ),
            (
                Event::ClientOutdated(ev::ClientOutdated::builder().build()),
                ConnectionState::ClientOutdated,
            ),
        ];
        for (e, want) in cases {
            assert_eq!(map(&e).state, Some(want));
        }
    }
}
