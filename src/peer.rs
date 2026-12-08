//! Notificação de peers do ecossistema Null (NullLock → NullGuard).
//!
//! Ao trancar/destrancar/remover um cofre, o NullLock avisa o NullGuard
//! (se instalado) por um arquivo-marcador em `<data_dir>/peers/` — o monitor
//! então aprova silenciosamente a alteração em vez de disparar alerta falso.
//! Best-effort e sem rede: falhar aqui nunca derruba a operação principal.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Grava um aviso de alteração legítima para o NullGuard. Não faz nada se o
/// data dir do NullGuard não existir (monitor não instalado/inicializado).
pub fn notify_nullguard(paths: &[&Path]) {
    let Some(data_dir) = nullguard_data_dir() else {
        return;
    };
    if !data_dir.is_dir() {
        return;
    }
    let peers = data_dir.join("peers");
    if std::fs::create_dir_all(&peers).is_err() {
        return;
    }
    let ts_ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    let paths_vec: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let json = serde_json::json!({
        "v": 1,
        "app": "nullock",
        "action": "changed",
        "paths": paths_vec,
        "ts_ns": ts_ns,
    });
    let name = format!("nullock-changed-{ts_ns}.json");
    let _ = std::fs::write(peers.join(name), json.to_string());
}

pub(crate) fn nullguard_data_dir() -> Option<PathBuf> {
    std::env::var_os("NULLGUARD_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".nullguard")))
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".nullguard"))
        })
}
