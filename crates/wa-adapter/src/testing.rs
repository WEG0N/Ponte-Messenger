//! Testes de contrato de [`WaEngine`]: toda implementação (simulada e real) precisa passar por eles.

use std::time::Duration;

use ponte_core_domain::{ConnectionState, DomainEvent};
use tokio::time::timeout;

use crate::{EngineError, WaEngine};

/// Espera um evento que satisfaça `pred`, até `limit`.
pub async fn wait_for<E: WaEngine>(
    engine: &E,
    rx: &mut tokio::sync::broadcast::Receiver<DomainEvent>,
    limit: Duration,
    pred: impl Fn(&DomainEvent) -> bool,
) -> Option<DomainEvent> {
    let _ = engine;
    timeout(limit, async {
        loop {
            match rx.recv().await {
                Ok(ev) if pred(&ev) => return Some(ev),
                Ok(_) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    })
    .await
    .ok()
    .flatten()
}

/// Contrato de ciclo de vida: iniciar, não iniciar duas vezes, parar, não parar duas vezes,
/// e o estado refletir o último `ConnectionChanged` emitido.
pub async fn lifecycle_contract<E: WaEngine>(engine: &E) {
    let mut rx = engine.subscribe();
    engine.start().await.expect("start");
    assert!(
        matches!(engine.start().await, Err(EngineError::AlreadyRunning)),
        "start duplo precisa falhar"
    );

    let ev = wait_for(engine, &mut rx, Duration::from_secs(5), |e| {
        matches!(e, DomainEvent::ConnectionChanged(_))
    })
    .await
    .expect("nenhum ConnectionChanged após start");
    if let DomainEvent::ConnectionChanged(s) = ev {
        assert_ne!(s, ConnectionState::LoggedOut);
    }

    engine.stop().await.expect("stop");
    assert!(
        matches!(engine.stop().await, Err(EngineError::NotRunning)),
        "stop duplo precisa falhar"
    );
    assert!(
        matches!(
            engine.state(),
            ConnectionState::Disconnected { .. } | ConnectionState::NotLinked
        ),
        "estado após stop: {:?}",
        engine.state()
    );
}
