# NullLock

🔒 Cofre de arquivos zero-knowledge para a linha de comando e janela nativa.

`#000000` · `#6A0DAD` — local-first, offline, leve, implacável.

![Rust](https://img.shields.io/badge/Rust-1.95-black?style=for-the-badge&logo=rust&logoColor=white&color=000000)
![Cifra](https://img.shields.io/badge/AES--256--GCM-ok-%236A0DAD?style=for-the-badge)
![KDF](https://img.shields.io/badge/Argon2id-64MiB-%236A0DAD?style=for-the-badge)
![Zero](https://img.shields.io/badge/zeroize-RAM-%23000000?style=for-the-badge)

---

Um gerenciador de cofres criptografados para **arquivos, executáveis e pastas inteiras** — 100% offline. Diferente de VeraCrypt (volumes fixos de disco) ou Cryptomator (pastas sincronizadas), o NullLock transforma cada arquivo sensível em um **contêiner `.nullock`** imutável e o restaura ou executa sob demanda, sem desperdiçar 1 KB de disco e **sem deixar rastro**.

## ✨ O arsenal

| Comando | O que faz |
|---|---|
| `nullock lock <arquivo>` | Comprime (zstd) + cifra (AES-256-GCM) e **destrói o original** com overwrite aleatório + zeros |
| `nullock lock-dir <pasta>` | Empacota a pasta (tar + zstd) e cifra num único cofre |
| `nullock unlock <cofre>` | Restaura o arquivo/pasta original, com tag de integridade verificada |
| `nullock run <cofre> [args…]` | 👻 **Execução fantasma**: roda o binário/script direto da RAM (`/dev/shm`) e **zera tudo** ao encerrar |
| `nullock copy <cofre>` | Copia o conteúdo de texto para o clipboard — **apagado automaticamente após 15 s** |
| `nullock view <cofre>` | 👁️ **Leitura segura**: abre PDF/TXT/imagem num visualizador direto da RAM (`/dev/shm`) e **tritura** o temporário ao fechar — zero rastro |
| `nullock guard-enable` / `guard-disable` | 🛡️ **Fail-closed**: só destranca (unlock/run/copy/view/remove) com o NullGuard ativo (heartbeat); em Safe Mode/queda do monitor, o cofre fica trancado |
| `nullock info <cofre>` | Metadados do cofre (cifra, KDF, tamanhos) — o nome original fica oculto |
| `nullock list [dir]` | Lista os cofres `.nullock` do diretório |
| `nullock wipe [-r] [-d]` | 🧹 **Modo pânico**: destrói os cabeçalhos dos cofres em milissegundos — recuperação matematicamente impossível |
| `nullock panic-set` | Define a senha de pânico exigida pelo `wipe` |
| `nullock gui` | 🖥️ Abre a **janela nativa** (identidade NullPass: sidebar, busca, cards, modais e toasts — preto + roxo, glassmorphism) |

O subcomando `gui` (e `nullock` sem argumentos) só sobe o servidor local quando lançado pela janela nativa (`NULLOCK_SHELL=1`) — a versão web via navegador foi removida. Abra sempre por `./desktop/run-linux.sh`.

## 🖥️ Janela nativa (`nullock gui`)

A GUI é uma **janela nativa frameless** (Electron) que carrega a UI **Tailwind/React** e conversa com o binário Rust via uma porta local `127.0.0.1` aleatória. A criptografia (Argon2id, AES-256-GCM, zeroização, `mlockall`, ghost, wipe) roda **inteira no processo Rust** — jamais no JS; na verdade, apenas relatórios de progresso e conteúdo recente de texto trafegam até a janela.

```bash
./desktop/run-linux.sh    # compila a UI + o binário + abre a janela
```

A janela reproduz a identidade do NullPass: barra de título própria com **drag** e controles de janela, **sidebar** (Cofres / Arquivos / Fila de trancamento) com seção de **segurança**, **busca instantânea** (atalho `/`), **cards** de cofre com ações, **modais** (trancar/destrancar/executar/modo pânico), **toasts** e **console ao vivo** (SSE) — inclusive a saída do fantasma em tempo real.

Além disso:

- **Fila de trancamento com drag & drop**: arraste arquivos/pastas do gerenciador direto para a fila — o caminho real é resolvido via `webUtils` e a fila é **persistida** em `~/.config/nullock/queue.json` (sobrevive ao fechar/reabrir a janela).
- **Destrancar abre a pasta**: ao destrancar, o gerenciador de arquivos do sistema abre automaticamente a pasta com os arquivos restaurados legíveis.
- **Botão trancar/destrancar**: no card do cofre, o mesmo botão alterna — `Destrancar` quando trancado e `Trancar novamente` quando o original está restaurado ao lado do bloco.

O servidor local escuta **só em loopback**, sem token e sem rotas que exponham segredos; as senhas trafegam na requisição local, são recebidas em `Zeroizing` e apagadas da RAM ao sair de escopo.

## 🔒 Núcleo criptográfico

- **Argon2id** com perfil padrão de 64 MiB (configurável) — resistente a GPU.
- **AES-256-GCM** com nonce aleatório por operação e verificação de integridade.
- **ChaCha20-Poly1305** como cifra alternativa por bloco (flag `--chacha`).
- **zstd** antes de cifrar (desligável com `--no-compress`).
- **zeroize**: senhas, chaves e plaintext são sobrescritos com zeros após o uso.
- **Escrita atômica**: o cofre é gravado em `temp` + `fsync` + `rename` (e `fsync` do diretório) — queda de energia **não** corrompe o contêiner.
- **Aprovação silenciosa no NullGuard**: trancar/destrancar/remover avisa o monitor via `<~/.nullguard>/peers/` — zero alerta falso.
- **Fail-closed opcional** (`guard-enable`): exige heartbeat do NullGuard; sem monitor ativo/íntegro (ex.: Safe Mode), o cofre não destranca.
- **mlockall** best-effort: trava as páginas do processo na RAM enquanto as chaves vivem (chip "RAM travada" na barra superior quando ativo).
- **Sem rede externa**: tudo acontece em loopback; nada sai da máquina.

## 🧹 Modo pânico

`nullock panic-set` grava um hash Argon2id em `~/.config/nullock/panic.key` (perms `0600`). `nullock wipe [-r] [-d]` destrói os cabeçalhos de todos os cofres `.nullock` do diretório — a partir do `wipe`, o conteúdo é irrecuperável, mesmo com a senha.

## 🔐 Segurança e garantias

- Senhas em `Zeroizing<String>` — apagadas da RAM ao sair de escopo.
- Execução fantasma direto da RAM; diretórios temporários zerados no cancelamento (Ctrl+C).
- O cofre é um único arquivo `.nullock` auto-contido e criptografado.
- Clipboard com auto-limpeza após 15 s (também no lock/wipe).
- Zero rede além do loopback; janela nativa restringe navegação externa.

## 📌 Avisos

- Se você esquecer a senha do cofre, **não há recuperação** — nem `wipe` ajuda (ele destrói tudo).
- `mlockall` depende do sistema; quando indisponível o app continua funcionando normalmente (sem aviso de falha na interface — o chip "RAM travada" simplesmente não aparece).

## 🛠️ Desenvolvimento

```bash
cargo build            # compila o binário
cd web && npm run build   # compila a UI embutida no binário
./desktop/run-linux.sh    # janela nativa (primeira execução baixa o Electron)
```

## 📜 Licença

MIT