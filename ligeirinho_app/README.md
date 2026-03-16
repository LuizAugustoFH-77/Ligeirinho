# ⚡ Ligeirinho — Gerenciador de Downloads e Torrents

Gerenciador de downloads de alta performance para Windows, construído do zero com **Rust** (backend) e **React** (frontend), empacotado com **Tauri v2**.

Suporta downloads HTTP com múltiplas conexões paralelas e **downloads via torrent** (magnet links e arquivos `.torrent`), possuindo uma interface moderna e fluida, com suporte nativo a temas Claro e Escuro, e layout totalmente responsivo.

---

## Índice

- [Arquitetura Geral](#arquitetura-geral)
- [Estrutura de Diretórios](#estrutura-de-diretórios)
- [Stack Tecnológica](#stack-tecnológica)
- [Backend Rust (src-tauri)](#backend-rust-src-tauri)
  - [app_state.rs & job_service.rs — Gerenciamento e Filas](#app_staters--job_servicers--gerenciamento-e-filas)
  - [downloader.rs — Motor HTTP](#downloaderrs--motor-http)
  - [torrent.rs — Motor de Torrents](#torrentrs--motor-de-torrents)
  - [scanner.rs — Scan Prévio de Fontes](#scannerrs--scan-prévio-de-fontes)
- [Frontend React (src)](#frontend-react-src)
  - [useAppController.ts — Lógica Central](#useappcontrollerts--lógica-central)
  - [Componentes UI](#componentes-ui)
  - [Design System (index.css)](#design-system-indexcss)
- [Comunicação IPC (Tauri Commands & Events)](#comunicação-ipc-tauri-commands--events)
- [Fluxos de Uso](#fluxos-de-uso)
- [Como Executar](#como-executar)

---

## Arquitetura Geral

O aplicativo utiliza uma arquitetura clássica do Tauri: um frontend leve e reativo construído com React, comunicando-se via IPC (Inter-Process Communication) com um backend de alta performance escrito em Rust. 

```text
┌──────────────────────────────────────────────────────────┐
│                      TAURI v2 SHELL                      │
│                                                          │
│  ┌─────────────────────┐    IPC     ┌──────────────────┐ │
│  │   FRONTEND (React)  │◄═════════►│  BACKEND (Rust)   │ │
│  │                     │  Commands  │                   │ │
│  │  • useAppController │  & Events  │  • app_state.rs  │ │
│  │  • UI Components    │           │  • job_service.rs│ │
│  │  • index.css        │           │  • downloader.rs │ │
│  │                     │           │  • torrent.rs    │ │
│  └─────────────────────┘           └──────────────────┘ │
│                                       │        │        │
│                              ┌────────┘        └──────┐ │
│                              ▼                        ▼ │
│                        ┌──────────┐          ┌─────────┐│
│                        │ reqwest  │          │librqbit ││
│                        │ memmap2  │          │  (DHT,  ││
│                        │  (HTTP)  │          │ peers)  ││
│                        └──────────┘          └─────────┘│
└──────────────────────────────────────────────────────────┘
```

---

## Estrutura de Diretórios

```text
ligeirinho_app/
├── src/                          # Frontend React
│   ├── components/               # Componentes UI (JobCard, Modals, Icons)
│   ├── hooks/                    # Hooks customizados (useAppController)
│   ├── App.tsx                   # Componente principal de visualização
│   ├── index.css                 # Estilos globais responsivos e theming (CSS Variáveis)
│   ├── ipc.ts                    # Declaração das chamadas Tauri e bindings IPC
│   ├── format.ts / selectors.ts  # Helpers lógicos e formatação
│   └── main.tsx                  # Entry point React
│
├── src-tauri/                    # Backend Rust + Config Tauri
│   ├── src/
│   │   ├── app_state.rs          # Gerenciamento de estado (Store) e persistência
│   │   ├── job_service.rs        # Controle de fila (Queue Pumping) e inspeção
│   │   ├── downloader.rs         # Motor de download HTTP (parallel chunks, memmap)
│   │   ├── torrent.rs            # Motor de torrents (librqbit)
│   │   ├── scanner.rs            # Análise inicial de URLs e arquivos
│   │   └── lib.rs                # Entry point, registra comandos IPC
│   │
│   ├── capabilities/             # Permissões ACL do Tauri
│   ├── Cargo.toml                # Dependências Rust
│   └── tauri.conf.json           # Config do Tauri (janela, frameless, etc.)
```

---

## Stack Tecnológica

| Camada        | Tecnologia             | Propósito                              |
|---------------|------------------------|----------------------------------------|
| **Runtime**   | Tauri v2               | Shell do desktop, segurança e WebView  |
| **Backend**   | Rust                   | Alta performance, I/O concorrente      |
| **HTTP**      | reqwest / memmap2      | Downloads HTTP/HTTPS paralelos com I/O direto |
| **Torrents**  | librqbit               | Engine BitTorrent (DHT, Peer exchange) |
| **Frontend**  | React + TypeScript     | Interface declarativa e tipada         |
| **Build**     | Vite                   | Desenvolvimento rápido e bundling otimizado |

---

## Backend Rust (src-tauri)

O backend em Rust foi refatorado para suportar uma máquina de estados unificada e concorrência limpa.

### `app_state.rs` & `job_service.rs` — Gerenciamento e Filas
Todo o estado do Ligeirinho (jobs em andamento, concluídos, e configurações do usuário) fica mantido em memória via RwLocks globais em `app_state.rs`, que são periodicamente serializados em `jobs.json` e `settings.json` (dentro da pasta AppData do SO).
- **`job_service.rs`** possui o algoritmo de *Queue Pumping*: sempre que um download termina, pausa ou é adicionado, a fila é reavaliada para garantir que até `max_concurrent_jobs` estejam ativos ao mesmo tempo.
- Também possui utilitários para abrir a pasta de destino nativa do SO localizando o arquivo baixado.

### `downloader.rs` — Motor HTTP
Motor especializado em downloads HTTP rápidos:
- Utiliza `reqwest` com suporte a headers range.
- Se o servidor permitir, fatia o arquivo em *N chunks* paralelos (ex: 8 conexões).
- Grava dados diretamente no disco usando arquivos mapeados em memória (`memmap2`) para zero-copy na escrita, maximizando IOPS de SSDs/NVMe.

### `torrent.rs` — Motor de Torrents
Impulsionado pelo `librqbit`, um cliente torrent otimizado em Rust:
- Cria sessões e baixa tanto arquivos `.torrent` locais quanto Magnet Links.
- Reporta peers conectados, *health* do swarm e lida com alocação transparente de arquivos complexos.
- Permite "Seed" contínuo até que o job seja explicitamente finalizado ou o limite de ratio seja alcançado.

### `scanner.rs` — Scan Prévio de Fontes
Antes de baixar, o backend analisa o conteúdo:
- **HTTP**: Envia requisições `HEAD` para determinar nomes reais de arquivos, tamanho via `Content-Length` e o suporte a divisões em chunks.
- **Torrents**: Abre `.torrent` files usando `serde_bencode` para extrair árvore de diretórios e tamanhos totais do pacote, permitindo o preview do Frontend.

---

## Frontend React (src)

O Frontend é completamente minimalista em dependências externas, garantindo performance de renderização máxima em grandes listas de downloads.

### `useAppController.ts` — Lógica Central
Hook gigante que serve como o *cérebro* da UI. Centraliza:
- Reatividade com o Backend, recebendo atualizações da lista de `jobs`.
- Sistema de intercepção de área de transferência (Clipboard) através de polling, sugerindo novos downloads quando o usuário copia URLs compatíveis.
- Lida com as chamadas de início/pausa/retorno dos downloads.
- Mantém métricas (cálculo de velocidade ETA baseada nos bytes recém trafegados).

### Componentes UI
- **`App.tsx`**: Contêiner geral. Possui um layout moderno e responsivo que reage ao tamanho da janela (Window frame), encolhendo os cards sem quebrar elementos.
- **`JobCard.tsx`**: O visual do item de download. Mostra metadados de Torrents/HTTP dependendo do tipo. A barra de progresso lida com gradientes de preenchimento. Possui botão de abrir pasta.
- **`PreviewModal.tsx` & `SettingsModal.tsx`**: Diálogos assíncronos onde o usuário define como o Ligeirinho deve agir (quantas conexões simultâneas globais, etc) ou analisa pacotes recém colados.
- **`Icons.tsx`**: Ícones vetoriais perfeitos (SVG puro com propriedades stroke adaptativas), baseados nos designs do Lucide-React.

### Design System (`index.css`)
Não depende de Tailwind ou bibliotecas.
- Baseado pesadamente em variáveis de ambiente CSS (`--accent-color`, `--text-main`, `--surface-1`).
- `data-theme="dark"` aplicado no `<html />` vira instantaneamente todas as variáveis de modo claro para escuro dependendo das preferências de sistema operacional (`prefers-color-scheme`).
- Grid responsiva baseada em `minmax` fracionário que reorganiza perfeitamente a leitura das velocidades dos downloads e das barras num design compacto quando o usuário comprime a janela do Windows.

---

## Comunicação IPC (Tauri Commands & Events)

O Frontend e o Backend se conversam constantemente através da ponte do Tauri. O fluxo de estados primários acontece por meio de eventos passivos, ou seja, o Backend emite as mudanças e o Frontend apenas reflete a realidade da máquina nativa.

- **Comandos de Ação**: `start_download`, `start_torrent`, `pause_download`, `pause_torrent`, `resume_download`, `resume_torrent`, `process_queue`, `scan_source`, `open_job_folder`.
- **Eventos Assíncronos (Backend → Frontend)**: 
  - `job-updated`: Emitido a cada ciclo de relógio com o payload do `PersistedJob` completo.
  - `job-removed`: Quando o usuário descarta um download ou limpa concluídos.

---

## Fluxos de Uso

### Adicionar um Download
1. Copie um link HTTP ou Magnet, ou clique no botão `[+] Procurar .torrent`.
2. O Backend irá processar (Scan) para desvendar tamanho ou metadados de peers.
3. Um painel de **Preview** exibe onde ele será salvo (com alerta se o arquivo já existir).
4. O app adiciona na fila local (pendente) e chama `pump_queue` para rodar imediatamente caso o limite de concorrência permita.

### Pausar, Cancelar e Recuperar (Persistence)
- Se a máquina do usuário fechar ou desligar, os Jobs que ainda não baixaram 100% acordam nos estados "Pausados" ou "Enfileirados" assim que o Ligeirinho abrir novamente, recuperando o progresso perfeitamente.
- Mudar para `Cancelar` e selecionar exclusão limpa os resquícios no HD e retira a entrada do histórico.
- Downloads prontos ("Concluídos") apresentam um botão de "Abrir Pasta de Destino", usando a API do Windows (explorer) para abrir diretamente no arquivo final.

---

## Como Executar

### Pré-requisitos
- **Rust** atualizado (`rustup`)
- **Node.js** 18+ + npm
- Utilitários de Build do **Tauri CLI** (C++ Build Tools para Windows)

### Ambiente de Desenvolvimento
```bash
# Na raiz do projeto ligeirinho_app
npm install

# Levanta o frontend (Vite) na porta 5173 
# Compila o binário Cargo (Demora a primeira vez)
npx tauri dev
```

### Build de Produção
```bash
npx tauri build
```
Os executáveis MSMS ou `.exe` otimizados estarão no diretório gerado `src-tauri/target/release/bundle/`.