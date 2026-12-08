//! Modo fail-closed (`nullock guard-enable`) — Q12.
//!
//! Quando ativado, o NullLock **só destranca** (unlock/run/copy/view/remove)
//! se o NullGuard estiver ativo e íntegro: exige um heartbeat recente
//! (`status.json` com `state == "ok"`) no data dir do monitor. Se o daemon
//! caiu, está em Safe Mode (serviços não sobem) ou está degradado, o cofre
//! permanece **trancado** por padrão — defesa fail-closed.
//!
//! Por padrão o modo fica DESLIGADO (não quebra quem usa só o NullLock);
//! ative com `nullock guard-enable` e desative com `nullock guard-disable`.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};

const GUARD_FILE: &str = "guard.json";
/// Janela máxima de validade do heartbeat (segundos).
const STALE_SECS: u64 = 6;

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
}

fn guard_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("nullock").join(GUARD_FILE))
}

pub fn is_enabled() -> bool {
    let Some(p) = guard_path() else {
        return false;
    };
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("enabled").and_then(|e| e.as_bool()))
        .unwrap_or(false)
}

pub fn enable() -> Result<()> {
    let p = guard_path()
        .ok_or_else(|| anyhow::anyhow!("não foi possível determinar o diretório de config"))?;
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&p, r#"{"enabled":true}"#)?;
    Ok(())
}

pub fn disable() -> Result<()> {
    if let Some(p) = guard_path() {
        let _ = fs::remove_file(p);
    }
    Ok(())
}

/// Fail-closed: se o modo guarda está ativo, exige heartbeat recente "ok".
pub fn check() -> Result<()> {
    if !is_enabled() {
        return Ok(());
    }
    let Some(data_dir) = crate::peer::nullguard_data_dir() else {
        bail!(
            "modo guarda ativo, mas o NullGuard não foi encontrado — cofre mantido trancado (fail-closed)"
        );
    };
    let Some(raw) = fs::read_to_string(data_dir.join("status.json")).ok() else {
        bail!(
            "modo guarda ativo, mas o NullGuard não está ativo — cofre mantido trancado (fail-closed). Inicie o NullGuard ou rode `nullock guard-disable`."
        );
    };
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
    let state = v.get("state").and_then(|s| s.as_str()).unwrap_or("");
    let ts_ns = v.get("ts_ns").and_then(|t| t.as_i64()).unwrap_or(0);
    let now_ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    evaluate(if state.is_empty() { None } else { Some(state) }, ts_ns, now_ns)
}

/// Lógica pura do fail-closed (separada para testes determinísticos).
fn evaluate(state: Option<&str>, ts_ns: i64, now_ns: i64) -> Result<()> {
    match state {
        None => bail!(
            "NullGuard não está ativo — cofre mantido trancado (fail-closed). Inicie o NullGuard ou rode `nullock guard-disable`."
        ),
        Some(s) if s != "ok" => bail!(
            "NullGuard degradado (estado '{s}') — cofre mantido trancado (fail-closed)"
        ),
        Some(_) => {}
    }
    if now_ns.saturating_sub(ts_ns) > (STALE_SECS as i64) * 1_000_000_000 {
        bail!(
            "heartbeat do NullGuard obsoleto — cofre mantido trancado (fail-closed). Inicie o NullGuard ou rode `nullock guard-disable`."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_accepts_recent_ok() {
        let now = 10_000_000_000i64;
        assert!(evaluate(Some("ok"), now - 1_000_000_000, now).is_ok());
    }

    #[test]
    fn evaluate_rejects_stale() {
        let now = 10_000_000_000i64;
        assert!(evaluate(Some("ok"), now - 60_000_000_000, now).is_err());
    }

    #[test]
    fn evaluate_rejects_degraded() {
        let now = 10_000_000_000i64;
        assert!(evaluate(Some("degraded"), now, now).is_err());
    }

    #[test]
    fn evaluate_rejects_missing() {
        let now = 10_000_000_000i64;
        assert!(evaluate(None, 0, now).is_err());
    }
}
