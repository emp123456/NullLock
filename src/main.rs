//! NullLock — cofre criptografado zero-knowledge para arquivos, executáveis
//! e pastas, 100% offline, via linha de comando.
//!
//! Identidade visual: preto (principal) + roxo escuro (secundário).

mod clip;
mod crypto;
mod events;
mod format;
mod ghost;
mod guard;
mod gui;
mod payload;
mod peer;
mod secure;
mod state;
mod ui;
mod vault;
mod view;
mod web;
mod wipe;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use anyhow::Result;
use clap::builder::styling::{AnsiColor, Color, Style};
use clap::builder::Styles;
use clap::{Parser, Subcommand};
use zeroize::Zeroizing;

use crate::crypto::{Cipher, DEFAULT_ITERATIONS, DEFAULT_MEM_KIB};
use crate::vault::LockOptions;

const DEFAULT_MEM_MIB: u32 = DEFAULT_MEM_KIB / 1024;

#[derive(Parser)]
#[command(
    name = "nullock",
    version,
    about = "Cofre criptografado zero-knowledge para arquivos, executáveis e pastas",
    long_about = "NullLock 🔒 — cofre local-first com arquitetura de células criptografadas.\n\
                  Tranca arquivos em contêineres .nullock (Argon2id + AES-256-GCM),\n\
                  executa binários direto da RAM (ghost) e apaga tudo no modo pânico.",
    styles = styles()
)]
struct Cli {
    /// Sem subcomando, abre a interface gráfica.
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Tranca um arquivo, substituindo o original pelo cofre .nullock
    Lock {
        /// Caminho do arquivo a trancar
        path: PathBuf,
        #[command(flatten)]
        crypto: CryptoOpts,
        /// Não remove o arquivo original após trancar
        #[arg(long)]
        keep: bool,
    },
    /// Tranca uma pasta inteira num único cofre (modo arquivo, estilo tar)
    LockDir {
        /// Caminho da pasta a trancar
        path: PathBuf,
        #[command(flatten)]
        crypto: CryptoOpts,
        /// Não remove a pasta original após trancar
        #[arg(long)]
        keep: bool,
    },
    /// Restaura o arquivo ou pasta original a partir do cofre
    Unlock {
        /// Caminho do cofre .nullock
        path: PathBuf,
        /// Diretório ou caminho de destino (padrão: diretório atual)
        dest: Option<PathBuf>,
        /// Sobrescreve o destino se já existir
        #[arg(long)]
        force: bool,
    },
    /// Apaga o cofre com segurança: confere a senha, libera o original ao lado
    /// (se ainda não estiver) e destrói o .nullock com shred
    Remove {
        /// Caminho do cofre .nullock
        path: PathBuf,
        /// Sobrescreve o destino já existente ao restaurar
        #[arg(long)]
        force: bool,
    },
    /// Execução fantasma: roda o binário/script direto da RAM e zera todo rastro
    Run {
        /// Caminho do cofre .nullock
        path: PathBuf,
        /// Argumentos repassados ao programa executado
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Mostra metadados do cofre (cifra, KDF, tamanhos) sem revelar o nome original
    Info {
        /// Caminho do cofre .nullock
        path: PathBuf,
    },
    /// Lista os cofres .nullock de um diretório
    List {
        /// Diretório a inspecionar (padrão: atual)
        dir: Option<PathBuf>,
    },
    /// Define a senha de pânico usada pelo `wipe`
    PanicSet,
    /// Modo pânico: destrói os cabeçalhos de todos os cofres .nullock
    Wipe {
        /// Varre subdiretórios recursivamente
        #[arg(short, long)]
        recursive: bool,
        /// Remove os cofres depois de destruir o cabeçalho
        #[arg(short = 'd', long)]
        delete: bool,
        /// Diretório a varrer (padrão: atual)
        dir: Option<PathBuf>,
    },
    /// Copia o conteúdo de texto do cofre para o clipboard (apagado em 15 s)
    Copy {
        /// Caminho do cofre .nullock
        path: PathBuf,
    },
    /// Abre o conteúdo do cofre num visualizador (RAM) e tritura ao fechar
    View {
        /// Caminho do cofre .nullock
        path: PathBuf,
    },
    /// Ativa o modo fail-closed: só destranca com o NullGuard ativo (heartbeat)
    GuardEnable,
    /// Desativa o modo fail-closed
    GuardDisable,
    /// Abre a interface gráfica (UI Tailwind/React servida da porta local)
    Gui,
}

/// Opções criptográficas compartilhadas entre lock e lock-dir.
#[derive(clap::Args, Clone)]
struct CryptoOpts {
    /// Não comprime antes de cifrar (dados já incompressíveis)
    #[arg(long)]
    no_compress: bool,
    /// Usa ChaCha20-Poly1305 em vez de AES-256-GCM
    #[arg(long)]
    chacha: bool,
    /// Memória do Argon2id em MiB (padrão 64)
    #[arg(long, default_value_t = DEFAULT_MEM_MIB)]
    memory: u32,
    /// Iterações do Argon2id (padrão 3)
    #[arg(long, default_value_t = DEFAULT_ITERATIONS)]
    iterations: u32,
}

impl CryptoOpts {
    fn into_lock_options(self, password: Option<Zeroizing<String>>) -> LockOptions {
        LockOptions {
            keep_original: false,
            no_compress: self.no_compress,
            cipher: if self.chacha {
                Cipher::ChaCha20Poly1305
            } else {
                Cipher::Aes256Gcm
            },
            mem_kib: self.memory.saturating_mul(1024).max(8 * 1024),
            iterations: self.iterations.max(1),
            parallelism: crypto::DEFAULT_PARALLELISM,
            password,
        }
    }
}

fn styles() -> Styles {
    let purple = Color::Rgb(clap::builder::styling::RgbColor(157, 78, 221));
    let dark_purple = Color::Rgb(clap::builder::styling::RgbColor(106, 13, 173));
    Styles::styled()
        .usage(Style::new().fg_color(Some(dark_purple)).bold())
        .header(Style::new().fg_color(Some(purple)).bold())
        .literal(Style::new().fg_color(Some(dark_purple)).bold())
        .placeholder(Style::new().fg_color(Some(purple)))
        .error(Style::new().fg_color(Some(Color::Ansi(AnsiColor::BrightRed))).bold())
        .valid(Style::new().fg_color(Some(purple)))
        .invalid(Style::new().fg_color(Some(Color::Ansi(AnsiColor::Red))))
}

fn main() {
    let cli = Cli::parse();

    // Trava as páginas do processo na RAM (best-effort): reduz vazamento de
    // chaves/plaintext para o swap em sistemas Linux.
    let memory_hardened = state::harden_memory();

    if let Err(e) = state::install_handler() {
        ui::error(&format!("{e:#}"));
        std::process::exit(1);
    }

    // Sem subcomando → abre a interface gráfica (`nullock` sozinho).
    let code = match cli.cmd {
        None | Some(Cmd::Gui) => {
            state::QUIET.store(true, Ordering::Relaxed);
            match gui::run() {
                Ok(()) => 0,
                Err(e) => {
                    // A janela desenha o próprio log, então o erro de boot
                    // precisa sair direto no stderr (ui::error é silenciado).
                    eprintln!("[nullock] ERRO: {e:#}");
                    1
                }
            }
        }
        Some(cmd) => {
            ui::banner();
            if !memory_hardened {
                ui::warn("mlockall indisponível — chaves/plaintext podem ir para o swap neste sistema");
            }
            match run(cmd) {
                Ok(code) => code,
                Err(e) => {
                    ui::error(&format!("{e:#}"));
                    1
                }
            }
        }
    };
    std::process::exit(code);
}

fn run(cmd: Cmd) -> Result<i32> {
    match cmd {
        Cmd::Lock { path, crypto, keep } => {
            let mut opts = crypto.into_lock_options(None);
            opts.keep_original = keep;
            ui::step(&format!("🔒 trancando '{}'…", path.display()));
            let vault = vault::lock_file(&path, &opts)?;
            ui::ok(&format!("cofre criado: {}", vault.display()));
            if keep {
                ui::warn("original preservado (--keep)");
            } else {
                ui::ok("original destruído com segurança (overwrite aleatório + zeros)");
            }
            Ok(0)
        }
        Cmd::LockDir { path, crypto, keep } => {
            let mut opts = crypto.into_lock_options(None);
            opts.keep_original = keep;
            ui::step(&format!("🔒 trancando pasta '{}'…", path.display()));
            let vault = vault::lock_dir(&path, &opts)?;
            ui::ok(&format!("cofre de pasta criado: {}", vault.display()));
            Ok(0)
        }
        Cmd::Unlock { path, dest, force } => {
            ui::step(&format!("🔓 destrancando '{}'…", path.display()));
            let res = vault::unlock(&path, dest.as_deref(), force, None)?;
            ui::ok(&format!("restaurado em '{}'", res.out_path.display()));
            Ok(0)
        }
        Cmd::Remove { path, force } => {
            ui::step(&format!("🗑 removendo bloco '{}'…", path.display()));
            let pw = ui::prompt_password("senha do cofre")?;
            let res = vault::remove_vault(&path, force, Some(pw))?;
            ui::ok(&format!(
                "cofre apagado — original liberado em '{}'",
                res.out_path.display()
            ));
            Ok(0)
        }
        Cmd::Run { path, args } => {
            ui::step(&format!("👻 execução fantasma de '{}'…", path.display()));
            let code = ghost::run(&path, &args, None, None)?;
            ui::ok("rastro zerado — nada restou no disco");
            Ok(code)
        }
        Cmd::Info { path } => {
            vault::info(&path)?;
            Ok(0)
        }
        Cmd::List { dir } => {
            let d = dir.unwrap_or_else(|| PathBuf::from("."));
            vault::list(&d)?;
            Ok(0)
        }
        Cmd::PanicSet => {
            wipe::panic_set()?;
            Ok(0)
        }
        Cmd::Wipe {
            recursive,
            delete,
            dir,
        } => {
            wipe::wipe(recursive, delete, dir.as_deref())?;
            Ok(0)
        }
        Cmd::Copy { path } => {
            clip::copy(&path, None)?;
            Ok(0)
        }
        Cmd::View { path } => {
            view::view(&path, None)?;
            Ok(0)
        }
        Cmd::GuardEnable => {
            guard::enable()?;
            ui::ok("modo guarda ativado — o cofre só destranca com o NullGuard ativo (fail-closed)");
            Ok(0)
        }
        Cmd::GuardDisable => {
            guard::disable()?;
            ui::ok("modo guarda desativado");
            Ok(0)
        }
        Cmd::Gui => {
            // Nunca chega aqui: tratado em `main` antes do banner.
            unreachable!()
        }
    }
}
