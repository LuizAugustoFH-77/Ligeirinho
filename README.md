<h1 align="center">
  <img src="./ligeirinho_app/public/icon.png" width="128" alt="Ligeirinho Logo">
  <br>
  ⚡ Ligeirinho
</h1>

<h4 align="center">Gerenciador de Downloads e Torrents moderno, focado em alta performance e construído com Rust + React (Tauri).</h4>

<p align="center">
  <a href="#recursos">Recursos</a> •
  <a href="#como-usar">Como Usar</a> •
  <a href="#arquitetura">Arquitetura</a> •
  <a href="#tecnologias">Tecnologias</a>
</p>

---

## 📸 Interface

> **Nota:** Adicione algumas screenshots do app rodando aqui (modo claro/escuro, lista de downloads, etc.).

## ✨ Recursos

- **Downloads Rápidos**: Motor HTTP desenvolvido em Rust utilizando múltiplas conexões paralelas (`reqwest` e `memmap2`) para I/O ultra-rápido.
- **Suporte a Torrents**: Integração completa com rede BitTorrent (via `librqbit`). Permite baixar via arquivos `.torrent` e Magnet Links (com suporte a DHT e Peer Exchange).
- **Gerenciamento Inteligente**: Filas de download, controle de processos (pausar, retomar, cancelar) e inspeção detalhada de status (peers, upload/download speed, ETA).
- **Interface Moderna**: UI reativa feita com React e animações fluidas. Temas **Claro** e **Escuro** com base nas preferências do sistema Windows.
- **Leve e Eficiente**: Consumo de RAM e CPU extremamente reduzido graças à eficiência do Tauri e backend em Rust, se comparado a soluções Electron.

## 🚀 Como Usar

### Pré-requisitos
- [Node.js](https://nodejs.org/) (v18 ou superior)
- [Rust](https://rustup.rs/) (cargo)
- Dependências de compilação do [Tauri para Windows](https://v2.tauri.app/start/prerequisites/).

### Instalação

1. Clone este repositório:
```bash
git clone https://github.com/SeuUsuario/Ligeirinho.git
cd Ligeirinho/ligeirinho_app
```

2. Instale as dependências do Frontend:
```bash
npm install
```

3. Execute o app em modo de desenvolvimento:
```bash
npm run tauri dev
```

4. Para gerar o build final (instalador e executável otimizado):
```bash
npm run tauri build
```

## 🏗️ Arquitetura

O aplicativo utiliza uma arquitetura dividida entre uma "Shell" local rápida e um backend de serviços em rede:

- **Frontend (React)**: Responsável pela renderização, controle de estados de tela (UI/UX) e envio de comandos/recebimento de eventos (IPC).
- **Backend (Rust)**: Gerencia o sistema de arquivos, conexões HTTP em massa, transações do protocolo BitTorrent e expõe as APIs locais para o Frontend.

## 💻 Tecnologias Utilizadas

- **[Tauri v2](https://v2.tauri.app/)**: Framework de construção de aplicações desktop multiplataforma.
- **[Rust](https://www.rust-lang.org/)**: Linguagem do backend para performance, threads seguras e I/O.
- **[React](https://react.dev/) + [TypeScript](https://www.typescriptlang.org/)**: Construção da interface de usuário tipada e declarativa.
- **[Vite](https://vitejs.dev/)**: Ferramenta de build do frontend.

---
*Feito com ⚡ e código nativo.*
