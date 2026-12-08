//! Interface gráfica do NullLock — `nullock gui`.
//!
//! O binário sobe um servidor HTTP local em `127.0.0.1` (porta aleatória) e
//! serve a UI embutida (Tailwind/React compilada em `web/dist`, gerada com
//! `npm --prefix web run build`). A janela nativa (`desktop/`, Electron)
//! lança este servidor com `NULLOCK_SHELL=1`, lê a URL do stdout e abre a
//! janela frameless sobre ela. A versão web (navegador do sistema) foi
//! removida: sem `NULLOCK_SHELL=1` o servidor recusa-se a subir.
//!
//! As operações do cofre chegam por `POST /api/*` e o console ao vivo
//! (inclusive a saída do fantasma) por SSE em `GET /api/events`. A fila de
//! trancamento é persistida em `~/.config/nullock/queue.json` (o "banco" da
//! fila) e recuperada ao iniciar.
//!
//! Segurança idêntica ao CLI: o servidor escuta só em loopback, sem token e
//! sem rotas que exponham segredos; as senhas trafegam na requisição local,
//! são recebidas em `Zeroizing` e apagadas da RAM ao sair de escopo.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::{json, Value};
use tiny_http::{Header as HttpHeader, Method, Request, Response, Server};
use zeroize::Zeroizing;

use include_dir::{include_dir, Dir};

use crate::crypto::{Cipher, DEFAULT_ITERATIONS, DEFAULT_MEM_KIB, DEFAULT_PARALLELISM};
use crate::events;
use crate::format::{self, Header};
use crate::state;
use crate::vault::{self, LockOptions, VAULT_EXT};
use crate::{clip, ghost, wipe};

static ASSETS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/web/dist");

/// Operações de API em voo (threads de requisição). Na saída, o servidor
/// espera por elas para nunca interromper um cofre no meio de um re-tranque.
static ACTIVE_OPS: AtomicUsize = AtomicUsize::new(0);

// ---------------------------------------------------------------------------
// Sessão de cofres destrancados (memória do processo Rust)
// ---------------------------------------------------------------------------
// A senha de cada cofre destrancado fica retida aqui — apenas em RAM — para
// permitir o re-trancamento automático e o re-tranque ao fechar a janela,
// sem pedir a senha de novo. Some assim que o cofre é re-trancado ou o
// processo encerra.

struct OpenVault {
    /// Senha do cofre (`Zeroizing`: apagada da RAM ao sair de escopo).
    pw: Zeroizing<String>,
    /// `true` para cofres de pasta (tar), `false` para arquivos.
    is_dir: bool,
    /// Caminho do bloco `.nullock` de origem (para o `relock` por bloco).
    block: PathBuf,
}

fn open_vaults() -> &'static Mutex<HashMap<PathBuf, OpenVault>> {
    static OPEN: OnceLock<Mutex<HashMap<PathBuf, OpenVault>>> = OnceLock::new();
    OPEN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registra um cofre destrancado na sessão (original restaurado → senha).
fn register_open(orig: PathBuf, block: PathBuf, is_dir: bool, pw: Zeroizing<String>) {
    open_vaults()
        .lock()
        .unwrap()
        .insert(orig, OpenVault { pw, is_dir, block });
}

/// Remove da sessão os cofres cujo original ou bloco é `path` (re-tranque,
/// apagar, etc.).
fn unregister_open(path: &Path) {
    open_vaults()
        .lock()
        .unwrap()
        .retain(|orig, v| orig != path && v.block != path);
}

/// Opções usadas ao re-trancar cofres abertos (senha fica fora; o re-tranque
/// reconstrói o bloco com a mesma identidade criptográfica do lock padrão).
fn relock_options() -> LockOptions {
    LockOptions {
        keep_original: false,
        no_compress: false,
        cipher: Cipher::Aes256Gcm,
        mem_kib: DEFAULT_MEM_KIB,
        iterations: DEFAULT_ITERATIONS,
        parallelism: DEFAULT_PARALLELISM,
        password: None,
    }
}

/// Re-tranca todos os cofres abertos da sessão e limpa a sessão. Usado pelo
/// auto-trancamento (watchdog da UI), pelo fechamento da janela (Electron
/// chama `POST /api/lock_open`) e pelo encerramento do processo.
fn lock_open_all() -> Value {
    let jobs: Vec<(PathBuf, bool, Zeroizing<String>)> = {
        let mut m = open_vaults().lock().unwrap();
        if m.is_empty() {
            return json!({
                "ok": true,
                "message": "nenhum cofre aberto",
                "data": {"done": 0, "total": 0}
            });
        }
        m.drain()
            .map(|(orig, v)| (orig, v.is_dir, v.pw))
            .collect()
    };

    let total = jobs.len();
    events::log("info", &format!("🔒 trancando {total} cofre(s) aberto(s)…"));
    let mut done = 0usize;
    for (idx, (path, is_dir, pw)) in jobs.into_iter().enumerate() {
        let mut opts = relock_options();
        opts.password = Some(pw);
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let res = if is_dir {
            vault::lock_dir(&path, &opts)
        } else {
            vault::lock_file(&path, &opts)
        };
        match res {
            Ok(out) => {
                done += 1;
                events::log(
                    "ok",
                    &format!("🔒 ({}/{total}) {name} → {}", idx + 1, out.display()),
                );
            }
            Err(e) => {
                events::log("err", &format!("✖ ({}/{total}) {name}: {e:#}", idx + 1));
            }
        }
        events::progress(idx + 1, total, &name);
    }
    let msg = format!("cofres re-trancados: {done}/{total}");
    events::done(true, &msg);
    json!({"ok": true, "message": msg, "data": {"done": done, "total": total}})
}

// ---------------------------------------------------------------------------
// Ponto de entrada
// ---------------------------------------------------------------------------

pub fn run() -> Result<()> {
    events::enable();
    state::WEB_MODE.store(true, Ordering::SeqCst);

    // Só a janela nativa (desktop/, Electron) pode subir o servidor: ela
    // lança o binário com NULLOCK_SHELL=1 e lê a URL do stdout. A versão web
    // (navegador do sistema) foi removida.
    if std::env::var("NULLOCK_SHELL").as_deref().ok() != Some("1") {
        return Err(anyhow::anyhow!(
            "a interface web via navegador foi removida.\n\
             Abra o NullLock pela janela nativa: ./desktop/run-linux.sh"
        ));
    }

    let server = Server::http("127.0.0.1:0")
        .map_err(|e| anyhow::anyhow!("falha ao subir o servidor local: {e}"))?;
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let base = format!("http://127.0.0.1:{port}");

    // Imprime a URL e deixa a janela nativa carregá-la.
    println!("NULLOCK_URL={base}");
    let _ = std::io::stdout().flush();

    // Encerramento limpo: SIGTERM (janela nativa), Ctrl+C ou janela morta
    // (Electron crashou) marcam SHUTDOWN; o loop abaixo detecta, re-tranca
    // os cofres abertos e encerra sem deixar rastro.
    install_shutdown_handlers();
    watch_parent_process();

    // Loop com timeout curto: além de servir requisições (cada uma numa
    // thread própria), observa o pedido de encerramento.
    loop {
        match server.recv_timeout(Duration::from_millis(250)) {
            Ok(Some(request)) => {
                std::thread::spawn(move || {
                    ACTIVE_OPS.fetch_add(1, Ordering::SeqCst);
                    let _ = handle(request);
                    ACTIVE_OPS.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Ok(None) => {}
            Err(_) => break,
        }
        if state::SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
    }

    // Fechando a janela (ou o processo): tranca os cofres abertos e zera
    // rastros temporários antes de encerrar. Se alguma operação ainda estiver
    // em voo (ex.: o próprio re-tranque), espera ela terminar para nunca
    // interromper um cofre no meio.
    let deadline = Instant::now() + Duration::from_secs(600);
    while ACTIVE_OPS.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = lock_open_all();
    state::cleanup_temp_dirs();
    Ok(())
}

// ---------------------------------------------------------------------------
// Roteamento
// ---------------------------------------------------------------------------

fn handle(request: Request) -> Result<()> {
    let url = request.url().to_string();
    let method = request.method().clone();

    if url == "/api/events" && method == Method::Get {
        return stream_events(request);
    }
    if let Some(op) = url.strip_prefix("/api/") {
        return match method {
            Method::Get if op == "state" => respond_json(request, api_state()),
            Method::Get if op == "queue" => respond_json(request, api_queue_get()),
            Method::Get if op == "settings" => respond_json(request, api_settings()),
            Method::Post => handle_api(request, op),
            _ => respond_json(
                request,
                json!({"ok": false, "message": "método não permitido"}),
            ),
        };
    }
    serve_static(request, &url)
}

fn handle_api(mut request: Request, op: &str) -> Result<()> {
    let mut body = String::new();
    let _ = request.as_reader().read_to_string(&mut body);
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

    let result = match op {
        "nav" => api_nav(&v),
        "nav_up" => api_nav_up(&v),
        "aliases" => api_aliases(),
        "alias" => api_alias(&v),
        "lock" => api_lock(&v),
        "unlock" => api_unlock(&v),
        "relock" => api_relock(&v),
        "lock_open" => lock_open_all(),
        "delete" => api_delete(&v),
        "run" => api_run(&v),
        "copy" => api_copy(&v),
        "info" => api_info(&v),
        "panic_status" => api_panic_status(),
        "panic_set" => api_panic_set(&v),
        "wipe" => api_wipe(&v),
        "cancel" => api_cancel(),
        "open" => api_open(&v),
        "queue" => api_queue_save(&v),
        "settings" => api_settings_save(&v),
        "resolve" => api_resolve(&v),
        _ => json!({"ok": false, "message": format!("operação desconhecida: {op}")}),
    };
    respond_json(request, result)
}

fn respond_json(request: Request, v: Value) -> Result<()> {
    let body = serde_json::to_vec(&v)?;
    let resp = Response::from_data(body)
        .with_header(HttpHeader::from_bytes(
            &b"Content-Type"[..],
            &b"application/json; charset=utf-8"[..],
        )
        .unwrap())
        .with_header(HttpHeader::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
    request.respond(resp)?;
    Ok(())
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn bool_field(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// SSE — console ao vivo
// ---------------------------------------------------------------------------

/// Entrega o fluxo de eventos ao cliente.
///
/// O tiny_http 0.12 não faz streaming de verdade: ele envolve o socket num
/// `BufWriter` de 1 KB que só é liberado quando a resposta termina — uma
/// resposta SSE nunca termina. Por isso usamos `Request::upgrade`: ela grava
/// os cabeçalhos e faz `flush()` imediatamente, devolvendo o controle cru do
/// socket; a partir daí escrevemos cada frame e liberamos na hora.
fn stream_events(request: Request) -> Result<()> {
    let resp = Response::empty(tiny_http::StatusCode(200))
        .with_header(HttpHeader::from_bytes(&b"Content-Type"[..], &b"text/event-stream"[..]).unwrap())
        .with_header(HttpHeader::from_bytes(&b"Cache-Control"[..], &b"no-cache"[..]).unwrap());
    let mut stream = request.upgrade("nullock.events", resp);

    loop {
        let ev = events::take();
        if ev.is_empty() {
            continue;
        }
        let frame = format!("data: {ev}\n\n");
        if stream.write_all(frame.as_bytes()).is_err() {
            break; // cliente desconectou (janela fechada / navegador saiu)
        }
        let _ = stream.flush();
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// API — estado / navegação / aliases
// ---------------------------------------------------------------------------

fn api_state() -> Value {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let snap = dir_snapshot(&cwd);
    json!({
        "ok": true,
        "data": {
            "name": "NullLock",
            "version": env!("CARGO_PKG_VERSION"),
            "cwd": cwd.to_string_lossy().to_string(),
            "memory_locked": state::MEMORY_LOCKED.load(Ordering::Relaxed),
            "panic_configured": wipe::panic_key_exists(),
            "dir": snap.get("data"),
        }
    })
}

fn api_nav(v: &Value) -> Value {
    let dir = str_field(v, "dir");
    let dir = if dir.is_empty() {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        PathBuf::from(dir)
    };
    dir_snapshot(&dir)
}

fn api_nav_up(v: &Value) -> Value {
    let dir = str_field(v, "dir");
    if dir.is_empty() {
        return json!({"ok": false, "message": "sem diretório atual"});
    }
    let cur = PathBuf::from(dir);
    match cur.parent() {
        Some(parent) => dir_snapshot(parent),
        None => json!({"ok": false, "message": "já está na raiz do sistema"}),
    }
}

fn dir_snapshot(dir: &Path) -> Value {
    if !dir.is_dir() {
        return json!({
            "ok": false,
            "message": format!("não é uma pasta: {}", dir.display())
        });
    }
    let mut entries: Vec<Value> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            let meta = match std::fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let is_dir = meta.is_dir();
            let is_vault =
                !is_dir && p.extension().map(|e| e == VAULT_EXT).unwrap_or(false);
            let size = if is_dir { 0 } else { meta.len() };
            let item_count = if is_dir {
                std::fs::read_dir(&p).map(|r| r.count()).unwrap_or(0)
            } else {
                0
            };
            entries.push(json!({
                "name": p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                "path": p.to_string_lossy().to_string(),
                "is_dir": is_dir,
                "is_vault": is_vault,
                "size": size,
                "items": item_count,
            }));
        }
    }
    entries.sort_by(|a, b| {
        b["is_dir"]
            .as_bool()
            .unwrap_or(false)
            .cmp(&a["is_dir"].as_bool().unwrap_or(false))
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["name"].as_str().unwrap_or(""))
            })
    });
    json!({
        "ok": true,
        "data": {
            "cwd": dir.to_string_lossy().to_string(),
            "is_root": dir.parent().is_none(),
            "entries": entries,
        }
    })
}

fn aliases_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/nullock/aliases.txt")
}

fn load_aliases() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(content) = std::fs::read_to_string(aliases_path()) {
        for line in content.lines() {
            let mut it = line.split('\u{0}');
            if let (Some(alias), Some(path)) = (it.next(), it.next()) {
                if !alias.is_empty() && !path.is_empty() {
                    map.insert(path.to_string(), alias.to_string());
                }
            }
        }
    }
    map
}

fn save_aliases(map: &HashMap<String, String>) {
    let path = aliases_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut out = String::new();
    for (path, alias) in map {
        out.push_str(alias);
        out.push('\u{0}');
        out.push_str(path);
        out.push('\n');
    }
    let _ = std::fs::write(path, out);
}

fn api_aliases() -> Value {
    let map = load_aliases();
    json!({"ok": true, "data": {"aliases": map}})
}

fn api_alias(v: &Value) -> Value {
    let path = str_field(v, "path");
    if path.is_empty() {
        return json!({"ok": false, "message": "caminho ausente"});
    }
    let mut map = load_aliases();
    let alias = str_field(v, "alias").trim().to_string();
    if alias.is_empty() {
        map.remove(&path);
    } else {
        map.insert(path, alias);
    }
    save_aliases(&map);
    json!({"ok": true, "message": "nome amigável atualizado"})
}

// ---------------------------------------------------------------------------
// Configurações persistidas (~/.config/nullock/settings.json)
// ---------------------------------------------------------------------------

fn settings_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/nullock/settings.json")
}

fn load_settings() -> Value {
    if let Ok(content) = std::fs::read_to_string(settings_path()) {
        if let Ok(v) = serde_json::from_str::<Value>(&content) {
            if let Some(mins) = v.get("auto_relock_minutes").and_then(Value::as_i64) {
                return json!({"auto_relock_minutes": mins.max(0)});
            }
        }
    }
    json!({"auto_relock_minutes": 0})
}

fn api_settings() -> Value {
    json!({"ok": true, "data": load_settings()})
}

fn api_settings_save(v: &Value) -> Value {
    let minutes = v
        .get("auto_relock_minutes")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 720);
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = serde_json::to_vec_pretty(&json!({"auto_relock_minutes": minutes}))
        .unwrap_or_default();
    if let Err(e) = std::fs::write(&path, payload) {
        return json!({"ok": false, "message": format!("não foi possível salvar as configurações: {e}")});
    }
    let txt = if minutes == 0 {
        "desativado".to_string()
    } else {
        format!("{minutes} min")
    };
    json!({"ok": true, "message": format!("auto-trancamento: {txt}")})
}

// ---------------------------------------------------------------------------
// API — operações do cofre
// ---------------------------------------------------------------------------

fn api_lock(v: &Value) -> Value {
    let items: Vec<(PathBuf, bool)> = v["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|i| {
                    let path = i.get("path")?.as_str()?;
                    if path.is_empty() {
                        return None;
                    }
                    let is_dir = i.get("is_dir").and_then(Value::as_bool).unwrap_or(false);
                    Some((PathBuf::from(path), is_dir))
                })
                .collect()
        })
        .unwrap_or_default();
    if items.is_empty() {
        return json!({"ok": false, "message": "nenhum item para trancar"});
    }
    let pw = Zeroizing::new(str_field(v, "pw"));
    if pw.is_empty() {
        return json!({"ok": false, "message": "informe a senha do cofre"});
    }
    let opts = LockOptions {
        keep_original: bool_field(v, "keep"),
        no_compress: bool_field(v, "no_compress"),
        cipher: if str_field(v, "cipher") == "chacha" {
            Cipher::ChaCha20Poly1305
        } else {
            Cipher::Aes256Gcm
        },
        mem_kib: DEFAULT_MEM_KIB,
        iterations: DEFAULT_ITERATIONS,
        parallelism: DEFAULT_PARALLELISM,
        password: Some(pw),
    };

    let total = items.len();
    events::log("info", &format!("🔒 trancando {total} item(ns) em lote…"));
    let mut ok_count = 0usize;
    // Pastas onde os cofres foram criados (uma por diretório distinto). A UI
    // usa isso para navegar até o local e mostrar os novos blocos na aba
    // Cofres — os itens arrastados podem vir de qualquer pasta do disco.
    let mut out_dirs: Vec<String> = Vec::new();
    for (idx, (path, is_dir)) in items.iter().enumerate() {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let res = if *is_dir {
            vault::lock_dir(path, &opts)
        } else {
            vault::lock_file(path, &opts)
        };
        match res {
            Ok(out) => {
                ok_count += 1;
                // Re-trancou um cofre da sessão: encerra a retenção da senha
                // para o watchdog/fechamento não insistirem no mesmo cofre.
                unregister_open(path);
                if let Some(parent) = out.parent() {
                    let p = parent.to_string_lossy().to_string();
                    if !out_dirs.contains(&p) {
                        out_dirs.push(p);
                    }
                }
                events::log(
                    "ok",
                    &format!("🔒 ({idx}/{total}) {name} → {out}", idx = idx + 1, out = out.display()),
                );
            }
            Err(e) => {
                events::log("err", &format!("✖ ({idx}/{total}) {name}: {e:#}", idx = idx + 1));
            }
        }
        events::progress(idx + 1, total, &name);
    }
    let msg = format!("lote concluído: {ok_count}/{total} trancado(s)");
    events::done(true, &msg);
    json!({
        "ok": true,
        "message": msg,
        "data": {"done": ok_count, "total": total, "dirs": out_dirs}
    })
}

fn api_delete(v: &Value) -> Value {
    let path = PathBuf::from(str_field(v, "path"));
    let pw = Zeroizing::new(str_field(v, "pw"));
    if pw.is_empty() {
        return json!({"ok": false, "message": "informe a senha do bloco"});
    }
    let force = bool_field(v, "force");
    events::log("info", &format!("🗑 removendo '{}' do cofre…", path.display()));
    match vault::remove_vault(&path, force, Some(pw)) {
        Ok(res) => {
            // O bloco saiu de circulação: encerra a sessão dele também.
            unregister_open(&path);
            let msg = format!(
                "🗑 bloco apagado — arquivo liberado em '{}'",
                res.out_path.display()
            );
            events::log("ok", &msg);
            if open_in_file_manager(&res.out_path) {
                events::log("info", "📂 pasta aberta com o arquivo liberado");
            }
            events::done(true, &msg);
            json!({"ok": true, "message": msg})
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::log("err", &msg);
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}

fn api_unlock(v: &Value) -> Value {
    let path = PathBuf::from(str_field(v, "path"));
    let pw = Zeroizing::new(str_field(v, "pw"));
    if pw.is_empty() {
        return json!({"ok": false, "message": "informe a senha do bloco"});
    }
    let dest = str_field(v, "dest");
    let dest_opt = if dest.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(dest.trim()))
    };
    let force = bool_field(v, "force");
    events::log("info", &format!("🔓 destrancando '{}'…", path.display()));
    match vault::unlock(&path, dest_opt.as_deref(), force, Some(pw.clone())) {
        Ok(res) => {
            let is_dir = res.is_dir;
            // Retém a senha na sessão (só RAM): o re-tranque automático e o
            // fechamento da janela re-trancam sem pedir a senha de novo.
            // Normaliza o original para caminho absoluto: com `dest` vazio o
            // original volta ao lado do cofre, e a UI compara caminhos
            // absolutos (re-tranque, apagar, fechar). A base é o diretório do
            // cofre, nunca o cwd do processo (que pode ser outro diretório).
            let mut orig = res.out_path.clone();
            if orig.is_relative() {
                let base = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                orig = base.join(&orig);
            }
            register_open(orig, path.clone(), is_dir, pw);
            let msg = format!("🔓 restaurado em '{}'", res.out_path.display());
            events::log("ok", &msg);
            if open_in_file_manager(&res.out_path) {
                events::log("info", "📂 pasta aberta com os arquivos restaurados");
            }
            events::done(true, &msg);
            json!({
                "ok": true,
                "message": msg,
                "data": {"out_path": res.out_path.to_string_lossy().to_string()}
            })
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::log("err", &msg);
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}

fn api_run(v: &Value) -> Value {
    let path = PathBuf::from(str_field(v, "path"));
    let pw = Zeroizing::new(str_field(v, "pw"));
    if pw.is_empty() {
        return json!({"ok": false, "message": "informe a senha do bloco"});
    }
    let args: Vec<std::ffi::OsString> = str_field(v, "args")
        .split_whitespace()
        .map(std::ffi::OsString::from)
        .collect();
    events::log("info", &format!("👻 execução fantasma de '{}'…", path.display()));
    let on_line: ghost::LineCallback = Box::new(move |line| {
        events::log("ghost", line);
    });
    match ghost::run(&path, &args, Some(pw), Some(on_line)) {
        Ok(code) => {
            let msg = format!("👻 executado (exit {code}) — rastro zerado, nada no disco");
            events::log("ok", &msg);
            events::done(true, &msg);
            json!({"ok": true, "message": msg, "data": {"exit_code": code}})
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::log("err", &msg);
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}

fn api_copy(v: &Value) -> Value {
    let path = PathBuf::from(str_field(v, "path"));
    let pw = Zeroizing::new(str_field(v, "pw"));
    if pw.is_empty() {
        return json!({"ok": false, "message": "informe a senha do bloco"});
    }
    events::log("info", &format!("📋 copiando '{}'…", path.display()));
    match clip::copy(&path, Some(pw)) {
        Ok(()) => {
            let msg = "📋 copiado para o clipboard — apagado automaticamente em 15 s";
            events::log("ok", msg);
            events::done(true, msg);
            json!({"ok": true, "message": msg})
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::log("err", &msg);
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}

fn api_info(v: &Value) -> Value {
    let path = PathBuf::from(str_field(v, "path"));
    let data = match std::fs::read(&path) {
        Ok(d) => d,
        Err(e) => return json!({"ok": false, "message": format!("{e:#}")}),
    };
    if data.len() < format::HEADER_LEN {
        return json!({"ok": false, "message": "arquivo pequeno demais para ser um bloco NullLock"});
    }
    let header = match Header::parse(&data[..format::HEADER_LEN]) {
        Ok(h) => h,
        Err(e) => return json!({"ok": false, "message": format!("{e:#}")}),
    };
    let cipher = match Cipher::from_id(header.cipher_id) {
        Ok(c) => c,
        Err(e) => return json!({"ok": false, "message": format!("{e:#}")}),
    };
    let compress = if header.compress_id == format::COMPRESS_ZSTD {
        "zstd (nível 6)".to_string()
    } else {
        "nenhuma".to_string()
    };
    let ty = if header.is_dir() {
        "pasta (arquivo tar)".to_string()
    } else {
        "arquivo".to_string()
    };
    let rows = [
        json!({"label": "cofre", "value": path.to_string_lossy().to_string()}),
        json!({"label": "tipo", "value": ty}),
        json!({"label": "cifra", "value": cipher.name()}),
        json!({"label": "compressão", "value": compress}),
        json!({
            "label": "KDF",
            "value": format!(
                "Argon2id · {} MiB · {} iterações",
                header.mem_kib / 1024,
                header.iterations
            )
        }),
        json!({
            "label": "ciphertext",
            "value": format!("{} bytes (múltiplo de {})", header.ct_len, format::PAD_BLOCK)
        }),
        json!({"label": "nome original", "value": "🔒 oculto (cifrado)"}),
    ];
    for row in &rows {
        events::log(
            "info",
            &format!("{label:>10} : {value}", label = row["label"], value = row["value"]),
        );
    }
    let msg = "metadados exibidos — o nome original permanece oculto";
    events::done(true, msg);
    json!({"ok": true, "message": msg, "data": {"rows": rows}})
}

fn api_panic_status() -> Value {
    json!({"ok": true, "data": {"configured": wipe::panic_key_exists()}})
}

fn api_panic_set(v: &Value) -> Value {
    let pw = Zeroizing::new(str_field(v, "pw"));
    let pw2 = Zeroizing::new(str_field(v, "pw2"));
    if pw.is_empty() || pw.as_bytes() != pw2.as_bytes() {
        return json!({"ok": false, "message": "as senhas de pânico não conferem (ou estão vazias)"});
    }
    events::log("info", "→ definindo senha de pânico…");
    match wipe::panic_set_with_password(pw) {
        Ok(()) => {
            let msg = "🔑 senha de pânico configurada — `wipe` fica armado";
            events::done(true, msg);
            json!({"ok": true, "message": msg})
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}

fn api_wipe(v: &Value) -> Value {
    let pw = Zeroizing::new(str_field(v, "pw"));
    if pw.is_empty() {
        return json!({"ok": false, "message": "informe a senha de pânico"});
    }
    let dir = str_field(v, "dir");
    let recursive = bool_field(v, "recursive");
    let delete = bool_field(v, "delete");
    let scan: Option<PathBuf> = if dir.trim().is_empty() {
        std::env::current_dir().ok()
    } else {
        Some(PathBuf::from(dir.trim()))
    };
    events::log("warn", &format!(
        "🧯 modo pânico em '{}'…",
        scan.as_deref().map(|p| p.display().to_string()).unwrap_or_else(|| ".".into())
    ));
    match wipe::wipe_with_password(recursive, delete, scan.as_deref(), pw) {
        Ok(()) => {
            let msg = "🧯 cabeçalhos destruídos — recuperação impossível";
            events::done(true, msg);
            json!({"ok": true, "message": msg})
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}

fn api_cancel() -> Value {
    state::CANCELLED.store(true, Ordering::SeqCst);
    let pid = state::CHILD_PID.load(Ordering::SeqCst);
    if pid > 0 {
        state::kill_child(pid, true);
        events::log("warn", "⏹ cancelamento solicitado — encerrando fantasma…");
    }
    json!({"ok": true, "message": "cancelamento solicitado"})
}

fn api_open(v: &Value) -> Value {
    let path = str_field(v, "path");
    if path.is_empty() {
        return json!({"ok": false, "message": "caminho ausente"});
    }
    if open_in_file_manager(Path::new(&path)) {
        json!({"ok": true, "message": "aberto no gerenciador de arquivos"})
    } else {
        json!({"ok": false, "message": "falha ao abrir no gerenciador de arquivos"})
    }
}

/// Abre um caminho no gerenciador de arquivos do sistema. Para arquivos,
/// abre a pasta que o contém; para pastas, abre a própria pasta.
fn open_in_file_manager(path: &Path) -> bool {
    let target = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf())
    };
    if !target.exists() {
        return false;
    }
    #[cfg(target_os = "linux")]
    let ok = std::process::Command::new("xdg-open").arg(&target).spawn().is_ok();
    #[cfg(target_os = "macos")]
    let ok = std::process::Command::new("open").arg(&target).spawn().is_ok();
    #[cfg(target_os = "windows")]
    let ok = std::process::Command::new("explorer").arg(&target).spawn().is_ok();
    ok
}

// ---------------------------------------------------------------------------
// API — fila de trancamento (persistida em ~/.config/nullock/queue.json)
// ---------------------------------------------------------------------------

fn queue_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/nullock/queue.json")
}

fn api_queue_get() -> Value {
    let data = std::fs::read_to_string(queue_path()).unwrap_or_else(|_| "[]".to_string());
    match serde_json::from_str::<Value>(&data) {
        Ok(items) => json!({"ok": true, "data": {"items": items}}),
        Err(_) => json!({"ok": true, "data": {"items": []}}),
    }
}

fn api_queue_save(v: &Value) -> Value {
    let items = v.get("items").cloned().unwrap_or_else(|| json!([]));
    let path = queue_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match serde_json::to_vec_pretty(&items) {
        Ok(bytes) => match std::fs::write(&path, bytes) {
            Ok(()) => json!({"ok": true, "message": "fila salva"}),
            Err(e) => json!({"ok": false, "message": format!("falha ao salvar a fila: {e:#}")}),
        },
        Err(e) => json!({"ok": false, "message": format!("fila inválida: {e:#}")}),
    }
}

/// Confere no disco os caminhos recebidos (drag & drop) e devolve os que
/// existem, com o tipo correto (pasta/arquivo) e o nome.
fn api_resolve(v: &Value) -> Value {
    let paths: Vec<String> = v["paths"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut items = Vec::new();
    for p in paths {
        let path = PathBuf::from(&p);
        if !path.exists() {
            continue;
        }
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| p.clone());
        items.push(json!({
            "path": p,
            "is_dir": path.is_dir(),
            "name": name,
        }));
    }
    json!({"ok": true, "data": {"items": items}})
}

// ---------------------------------------------------------------------------
// Estáticos — a UI embutida (Tailwind/React)
// ---------------------------------------------------------------------------

fn serve_static(request: Request, url: &str) -> Result<()> {
    let mut path = url.split('?').next().unwrap_or("/");
    if path == "/" {
        path = "index.html";
    } else {
        path = path.trim_start_matches('/');
    }
    let file = ASSETS.get_file(path).or_else(|| ASSETS.get_file("index.html"));
    match file {
        Some(file) => {
            let mime = mime_for(path);
            let resp = Response::from_data(file.contents().to_vec())
                .with_header(
                    HttpHeader::from_bytes(&b"Content-Type"[..], mime.as_bytes()).unwrap(),
                )
                .with_header(HttpHeader::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
            request.respond(resp)?;
        }
        None => {
            let resp = Response::from_string(
                "UI não compilada. Rode `npm --prefix web run build` e depois `cargo build`.",
            )
            .with_status_code(404);
            request.respond(resp)?;
        }
    }
    Ok(())
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

// ---------------------------------------------------------------------------
// Encerramento limpo — re-tranca ao fechar
// ---------------------------------------------------------------------------

/// Instala o handler de SIGTERM (enviado pela janela nativa ao encerrar). O
/// handler só marca o pedido; o loop do servidor faz o re-tranque e sai.
#[cfg(unix)]
fn install_shutdown_handlers() {
    extern "C" fn on_sigterm(_sig: libc::c_int) {
        state::SHUTDOWN.store(true, Ordering::SeqCst);
    }
    unsafe {
        libc::signal(libc::SIGTERM, on_sigterm as *const () as libc::sighandler_t);
    }
}

#[cfg(not(unix))]
fn install_shutdown_handlers() {}

/// Se a janela nativa (Electron) morrer sem avisar (crash, kill), o servidor
/// órfão detecta a mudança de pai e se encerra sozinho — trancando antes
/// qualquer cofre aberto.
#[cfg(unix)]
fn watch_parent_process() {
    let parent = unsafe { libc::getppid() };
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if unsafe { libc::getppid() } != parent {
            state::SHUTDOWN.store(true, Ordering::SeqCst);
            break;
        }
    });
}

#[cfg(not(unix))]
fn watch_parent_process() {}

// ---------------------------------------------------------------------------
// API — re-tranque de um cofre aberto (sem pedir a senha de novo)
// ---------------------------------------------------------------------------

/// `POST /api/relock` — re-tranca um cofre destrancado nesta sessão usando a
/// senha retida em memória. `path` é o caminho do bloco `.nullock` (ou do
/// original restaurado). Se a senha não estiver mais retida, devolve erro
/// para a UI cair no fluxo com senha.
fn api_relock(v: &Value) -> Value {
    let path = PathBuf::from(str_field(v, "path"));
    if path.as_os_str().is_empty() {
        return json!({"ok": false, "message": "caminho ausente"});
    }
    let found = {
        let m = open_vaults().lock().unwrap();
        m.iter()
            .find(|(orig, e)| **orig == path || e.block == path)
            .map(|(orig, e)| (orig.clone(), e.is_dir, e.pw.clone()))
    };
    let (orig, is_dir, pw) = match found {
        Some(x) => x,
        None => {
            return json!({
                "ok": false,
                "message": "a senha deste cofre não está retida nesta sessão — informe a senha"
            })
        }
    };

    let mut opts = relock_options();
    opts.password = Some(pw);
    let res = if is_dir {
        vault::lock_dir(&orig, &opts)
    } else {
        vault::lock_file(&orig, &opts)
    };
    match res {
        Ok(out) => {
            unregister_open(&orig);
            let msg = format!("🔒 re-trancado em '{}'", out.display());
            events::log("ok", &msg);
            events::done(true, "cofre re-trancado");
            json!({"ok": true, "message": msg})
        }
        Err(e) => {
            let msg = format!("{e:#}");
            events::log("err", &msg);
            events::done(false, &msg);
            json!({"ok": false, "message": msg})
        }
    }
}
