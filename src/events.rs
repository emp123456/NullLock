//! Bus de eventos da interface web — consolida linhas de log, progresso e
//! resultados das operações e os entrega à UI via SSE (`/api/events`).
//!
//! Todo o backend (`vault`/`ghost`/`wipe`/`clip`/`ui`) reporta pelo `ui::*`;
//! em modo web esses relatórios são capturados aqui, evitando que o núcleo
//! conheça o protocolo da janela. Thread-safe: as operações rodam em threads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// `true` quando a GUI web está ativa — `ui::*` passa a emitir eventos.
static CAPTURE: AtomicBool = AtomicBool::new(false);

struct Bus {
    buf: Mutex<Vec<String>>,
    cond: Condvar,
}

static BUS: OnceLock<Bus> = OnceLock::new();

fn bus() -> &'static Bus {
    BUS.get_or_init(|| Bus {
        buf: Mutex::new(Vec::new()),
        cond: Condvar::new(),
    })
}

pub fn enable() {
    CAPTURE.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    CAPTURE.load(Ordering::Relaxed)
}

fn push(json: String) {
    let b = bus();
    let mut buf = b.buf.lock().unwrap();
    if buf.len() >= 1500 {
        buf.remove(0);
    }
    buf.push(json);
    b.cond.notify_all();
}

/// Aguarda o próximo evento e o devolve (loop SSE). Bloqueia até haver algo.
pub fn take() -> String {
    let b = bus();
    let mut buf = b.buf.lock().unwrap();
    loop {
        if let Some(s) = buf.first() {
            let s = s.clone();
            buf.remove(0);
            return s;
        }
        let (guard, _) = b
            .cond
            .wait_timeout(buf, Duration::from_millis(2500))
            .unwrap();
        buf = guard;
    }
}

fn j(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Linha de console (kind: info | ok | warn | err | ghost).
pub fn log(kind: &str, text: &str) {
    if !enabled() {
        return;
    }
    push(format!(
        "{{\"type\":\"log\",\"kind\":{kind},\"text\":{text}}}",
        kind = j(kind),
        text = j(text)
    ));
}

pub fn progress(done: usize, total: usize, label: &str) {
    if !enabled() {
        return;
    }
    push(format!(
        "{{\"type\":\"progress\",\"done\":{done},\"total\":{total},\"label\":{label}}}",
        done = done,
        total = total,
        label = j(label)
    ));
}

/// Conclusão de uma operação (gera toast na UI).
pub fn done(ok: bool, message: &str) {
    if !enabled() {
        return;
    }
    push(format!(
        "{{\"type\":\"done\",\"ok\":{ok},\"message\":{message}}}",
        ok = ok,
        message = j(message)
    ));
}
