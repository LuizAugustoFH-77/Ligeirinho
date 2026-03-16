# Ligeirinho: como iniciar e usar

Este guia mostra apenas como instalar, abrir e usar o app.

## Requisitos

- Node.js 18 ou superior
- Rust 1.77.2 ou superior
- Windows

## Instalar dependencias

No diretório do projeto:

```powershell
cd C:\Users\Dede\Documents\Codes\Ligeirinho\ligeirinho_app
npm install
```

## Iniciar em desenvolvimento

```powershell
cd C:\Users\Dede\Documents\Codes\Ligeirinho\ligeirinho_app
npx tauri dev
```

Isso abre o app desktop com frontend React e backend Rust juntos.

## Gerar build

```powershell
cd C:\Users\Dede\Documents\Codes\Ligeirinho\ligeirinho_app
npx tauri build
```

Os arquivos gerados ficam em `src-tauri\target\release\bundle\`.

## Como usar

### 1. Baixar por link HTTP

1. Abra o app.
2. Cole a URL no campo principal.
3. Clique em `Baixar`.
4. Revise o preview.
5. Ajuste nome do arquivo, pasta de destino, conexões e fila se quiser.
6. Clique em `Iniciar` ou `Enfileirar`.

### 2. Baixar por arquivo `.torrent`

1. Abra o app.
2. Clique no botão de selecionar torrent.
3. Escolha o arquivo `.torrent`.
4. Revise o preview dos arquivos.
5. Escolha a pasta de destino.
6. Clique em `Iniciar` ou `Enfileirar`.

### 3. Baixar por magnet link

1. Cole o magnet link no campo principal.
2. Clique em `Baixar`.
3. Confirme o preview.
4. Inicie o download.

### 4. Controlar downloads

Cada card de download mostra:

- `Pausar`
- `Retomar`
- `Cancelar`
- velocidade
- progresso
- ETA
- destino

Nos torrents, o card tambem mostra peers, medias de velocidade, pico e diagnostico do swarm.

### 5. Ajustar preferencias

No botao de preferencias voce pode configurar:

- pasta padrao
- conexoes HTTP padrao
- quantidade de jobs simultaneos
- fila automatica
- abrir ao concluir
- manter seeding
- limpar concluidos automaticamente
- monitorar clipboard

## Dicas de uso

- Se quiser evitar iniciar tudo ao mesmo tempo, ative a fila automatica.
- Se um servidor HTTP nao suportar resume, o app retoma do zero.
- Se um torrent estiver lento, veja o diagnostico no card para entender se o problema e swarm fraco, poucos peers ou metadata pendente.

## Comandos uteis

Rodar testes e checks:

```powershell
npm run smoke
```

Gerar benchmark de torrent:

```powershell
npm run benchmark:torrent
```
