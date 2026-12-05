//! Testes de integração da sincronização num binário só. Eram 39 arquivos, cada um virando um programa ligado à
//! parte com todas as dependências: só a ligação somava minutos no pipeline. Cada arquivo continua um módulo
//! próprio (`cargo test -p ponte-sync --test suite perf::` roda só os de um arquivo). Os proptests (convergence e
//! lid_merge) ficam fora, em binários próprios: o pipeline roda os dois com 10 000 e 2 000 casos.

#[path = "../common/mod.rs"]
mod common;

mod actions;
mod admin_revoke;
mod avatars;
mod business;
mod calls;
mod cards;
mod channels;
mod chat_lists;
mod chunked;
mod community;
mod events;
mod favorites;
mod forward;
mod gallery;
mod groups;
mod interactions;
mod locked;
mod media;
mod older;
mod outbox;
mod pending;
mod perf;
mod pins;
mod polls;
mod private_reply;
mod quoted_names;
mod report;
mod scheduled;
mod search;
mod self_chat;
mod semantics;
mod settings;
mod shells;
mod status;
mod stickers;
mod storage;
mod timers;
mod transcripts;
mod view_once;
