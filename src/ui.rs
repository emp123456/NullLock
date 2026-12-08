//! Interface do terminal — branding NullLock: preto (principal) + roxo escuro (secundário).
//!
//! Toda a identidade visual do CLI (banner, barras, mensagens) vive aqui.

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::Ordering;

/// Truecolor ANSI. Roxo escuro (#6A0DAD) é a cor secundária do NullLock.
pub const PURPLE: &str = "\x1b[38;2;106;13;173m";
/// Preto puro (cor principal) usado como fundo de banners.
pub const BLACK_BG: &str = "\x1b[48;2;0;0;0m";
/// Branco levemente arroxeado para texto principal.
pub const WHITE: &str = "\x1b[38;2;232;230;240m";
/// Cinza apagado para texto secundário.
pub const GRAY: &str = "\x1b[38;2;122;122;140m";
pub const BOLD: &str = "\x1b[1m";
pub const RESET: &str = "\x1b[0m";

pub fn purple(s: &str) -> String {
    format!("{PURPLE}{s}{RESET}")
}

pub fn purple_bold(s: &str) -> String {
    format!("{PURPLE}{BOLD}{s}{RESET}")
}

pub fn white_bold(s: &str) -> String {
    format!("{WHITE}{BOLD}{s}{RESET}")
}

pub fn gray(s: &str) -> String {
    format!("{GRAY}{s}{RESET}")
}

fn stderr_is_tty() -> bool {
    io::stderr().is_terminal()
}

/// Verdadeiro no modo GUI: a janela desenha seu próprio log e nada deve ser
/// impresso no terminal (nem mesmo o banner ou barras de progresso).
pub fn quiet() -> bool {
    crate::state::QUIET.load(Ordering::Relaxed)
}

/// Imprime um passo de progresso: "  → passo…"
pub fn step(msg: &str) {
    crate::events::log("info", msg);
    if quiet() {
        return;
    }
    if stderr_is_tty() {
        eprintln!("{}", purple("  ◈ ") + msg);
    } else {
        eprintln!("[nullock] {msg}");
    }
}

pub fn ok(msg: &str) {
    crate::events::log("ok", msg);
    if quiet() {
        return;
    }
    if stderr_is_tty() {
        eprintln!("{}", purple_bold("  ✔ ") + &white_bold(msg));
    } else {
        eprintln!("[nullock] OK: {msg}");
    }
}

pub fn warn(msg: &str) {
    crate::events::log("warn", msg);
    if quiet() {
        return;
    }
    if stderr_is_tty() {
        eprintln!("{}", purple_bold("  ⚠ ") + &format!("{WHITE}{msg}{RESET}"));
    } else {
        eprintln!("[nullock] AVISO: {msg}");
    }
}

pub fn error(msg: &str) {
    crate::events::log("err", msg);
    if quiet() {
        return;
    }
    if stderr_is_tty() {
        eprintln!("{PURPLE}{BOLD}  ✖ {RESET}{WHITE}{BOLD}{msg}{RESET}");
    } else {
        eprintln!("[nullock] ERRO: {msg}");
    }
}

/// Banner "NullLock" desenhado em roxo escuro sobre fundo preto.
pub fn banner() {
    if quiet() || !stderr_is_tty() {
        return;
    }
    let art = r#"
   ███╗   ██╗██╗   ██╗██╗     ██╗      ██████╗  ██████╗██╗  ██╗
   ████╗  ██║██║   ██║██║     ██║     ██╔═══██╗██╔════╝██║ ██╔╝
   ██╔██╗ ██║██║   ██║██║     ██║     ██║   ██║██║     █████╔╝
   ██║╚██╗██║██║   ██║██║     ██║     ██║   ██║██║     ██╔═██╗
   ██║ ╚████║╚██████╔╝███████╗███████╗╚██████╔╝╚██████╗██║  ██╗
   ╚═╝  ╚═══╝ ╚═════╝ ╚══════╝╚══════╝ ╚═════╝  ╚═════╝╚═╝  ╚═╝
"#;
    eprintln!("{BLACK_BG}{PURPLE}{BOLD}{art}{RESET}");
    eprintln!(
        "{}",
        gray("   cofre de arquivos zero-knowledge · AES-256-GCM · Argon2id")
    );
    eprintln!();
}

// ---------------------------------------------------------------------------
// Barra de progresso
// ---------------------------------------------------------------------------

pub struct Progress {
    total: u64,
    done: u64,
    label: String,
    last_len: usize,
    enabled: bool,
}

impl Progress {
    pub fn new(label: &str, total: u64) -> Self {
        Self {
            total: total.max(1),
            done: 0,
            label: label.to_string(),
            last_len: 0,
            enabled: stderr_is_tty() && !quiet(),
        }
    }

    pub fn add(&mut self, n: u64) {
        self.done += n;
        self.render();
    }

    fn render(&mut self) {
        if !self.enabled {
            return;
        }
        let pct = (self.done as f64 / self.total as f64 * 100.0).min(100.0);
        let width = 24usize;
        let filled = ((pct / 100.0) * width as f64) as usize;
        let bar: String = (0..width)
            .map(|i| {
                if i < filled {
                    format!("{PURPLE}█{RESET}")
                } else {
                    format!("{BLACK_BG} {RESET}")
                }
            })
            .collect();
        let line = format!("  {} {bar} {:5.1}%  {}", self.label, pct, self.done);
        let truncated = truncate_to(&line, self.last_len.max(line.len()));
        self.last_len = truncated.len();
        eprint!("\r{truncated}");
        let _ = io::stderr().flush();
    }

    /// Finaliza a barra, limpando a linha e imprimindo o total.
    pub fn finish(&mut self, done_msg: &str) {
        if self.enabled {
            eprint!("\r{}\r", " ".repeat(self.last_len.max(1)));
            let _ = io::stderr().flush();
        }
        ok(done_msg);
    }
}

fn truncate_to(s: &str, len: usize) -> String {
    if s.len() <= len {
        return s.to_string();
    }
    let mut out: String = s.chars().take(len).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------------------
// Prompt de senha
// ---------------------------------------------------------------------------

/// Lê a senha do usuário. Se `NULLOCK_PASS` estiver definido no ambiente,
/// usa esse valor (útil para automação; menos seguro).
pub fn prompt_password(label: &str) -> std::io::Result<zeroize::Zeroizing<String>> {
    if let Ok(env_pass) = std::env::var("NULLOCK_PASS") {
        return Ok(zeroize::Zeroizing::new(env_pass));
    }
    let mut prompt = String::from("  ");
    prompt.push_str(&purple_bold("🔐 "));
    prompt.push_str(label);
    prompt.push_str(": ");
    // Remove cor se não for tty (rpassword esconde a entrada).
    let plain = if std::io::stdin().is_terminal() {
        prompt
    } else {
        format!("{}: ", label.trim_end_matches(':'))
    };
    match rpassword::prompt_password(&plain) {
        Ok(p) => Ok(zeroize::Zeroizing::new(p)),
        Err(e) => Err(e),
    }
}

/// Pede a senha duas vezes e confere que são iguais.
pub fn prompt_password_twice(label: &str) -> anyhow::Result<zeroize::Zeroizing<String>> {
    let a = prompt_password(label)?;
    if !std::io::stdin().is_terminal() && std::env::var("NULLOCK_PASS").is_ok() {
        return Ok(a);
    }
    let b = prompt_password(&format!("repita {label}"))?;
    if a.as_bytes() != b.as_bytes() {
        anyhow::bail!("as senhas não conferem");
    }
    Ok(a)
}
