use reqwest::header::{ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use reqwest::StatusCode;
use serde::Serialize;
use url::Url;

#[derive(Clone, Serialize)]
pub struct FilePreviewEntry {
    pub name: String,
    pub size: u64,
    pub index: usize,
}

#[derive(Clone, Serialize)]
pub struct SourcePreview {
    pub source_type: String,
    pub total_size: u64,
    pub file_count: usize,
    pub files: Vec<FilePreviewEntry>,
    pub source: String,
    pub name: String,
    pub supports_ranges: bool,
}

fn looks_like_torrent_source(source: &str) -> bool {
    if source.starts_with("magnet:") {
        return true;
    }

    if source.starts_with("http://") || source.starts_with("https://") {
        return Url::parse(source)
            .ok()
            .map(|url| url.path().to_ascii_lowercase().ends_with(".torrent"))
            .unwrap_or(false);
    }

    source.to_ascii_lowercase().ends_with(".torrent")
}

fn parse_content_disposition_filename(value: &str) -> Option<String> {
    value
        .split(';')
        .find_map(|part| {
            let trimmed = part.trim();
            trimmed
                .strip_prefix("filename=")
                .map(|name| name.trim_matches('"').to_string())
        })
        .filter(|name| !name.is_empty())
}

fn filename_from_url(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()
                .and_then(|segments| segments.last().map(|s| s.to_string()))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "arquivo_desconhecido".to_string())
}

fn parse_content_range_total(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.parse::<u64>().ok()
}

/// Scan an HTTP URL with HEAD and GET fallback to collect metadata without starting the job.
async fn scan_http(url: &str) -> Result<SourcePreview, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| format!("Client error: {}", e))?;

    let mut content_length: Option<u64> = None;
    let mut supports_ranges = false;
    let mut filename: Option<String> = None;

    if let Ok(response) = client.head(url).send().await {
        if response.status().is_success() {
            content_length = response
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            supports_ranges = response
                .headers()
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.eq_ignore_ascii_case("bytes"))
                .unwrap_or(false);
            filename = response
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_disposition_filename);
        }
    }

    if content_length.is_none() || filename.is_none() {
        let response = client
            .get(url)
            .header(RANGE, "bytes=0-0")
            .send()
            .await
            .map_err(|e| format!("Fallback GET falhou: {}", e))?;

        if !response.status().is_success() && response.status() != StatusCode::PARTIAL_CONTENT {
            return Err(format!("Servidor retornou erro HTTP {}", response.status()));
        }

        if content_length.is_none() {
            content_length = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total)
                .or_else(|| {
                    response
                        .headers()
                        .get(CONTENT_LENGTH)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse::<u64>().ok())
                });
        }

        supports_ranges |= response.status() == StatusCode::PARTIAL_CONTENT;
        supports_ranges |= response
            .headers()
            .get(ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false);

        if filename.is_none() {
            filename = response
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_disposition_filename);
        }
    }

    let filename = filename.unwrap_or_else(|| filename_from_url(url));
    let total = content_length.unwrap_or(0);

    Ok(SourcePreview {
        source_type: "http".to_string(),
        total_size: total,
        file_count: 1,
        files: vec![FilePreviewEntry {
            name: filename.clone(),
            size: total,
            index: 0,
        }],
        source: url.to_string(),
        name: filename,
        supports_ranges,
    })
}

/// Scan a .torrent file or magnet link to list files.
async fn scan_torrent(source: &str) -> Result<SourcePreview, String> {
    if source.starts_with("magnet:") {
        let name = source
            .split("dn=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .map(|s| urlencoding::decode(s).unwrap_or_default().to_string())
            .unwrap_or_else(|| "Magnet Link".to_string());

        return Ok(SourcePreview {
            source_type: "torrent".to_string(),
            total_size: 0,
            file_count: 0,
            files: vec![],
            source: source.to_string(),
            name,
            supports_ranges: false,
        });
    }

    let torrent_bytes: Vec<u8> = if source.starts_with("http:") || source.starts_with("https:") {
        reqwest::Client::new()
            .get(source)
            .send()
            .await
            .map_err(|e| format!("Falha ao baixar .torrent: {}", e))?
            .bytes()
            .await
            .map_err(|e| format!("Erro lendo body do torrent: {}", e))?
            .to_vec()
    } else {
        std::fs::read(source).map_err(|e| format!("Falha ao ler arquivo .torrent: {}", e))?
    };

    parse_torrent_bytes(&torrent_bytes, source)
}

#[derive(serde::Deserialize)]
struct TorrentFile {
    info: TorrentInfo,
}

#[derive(serde::Deserialize)]
struct TorrentInfo {
    name: Option<serde_bytes::ByteBuf>,
    #[serde(default)]
    length: Option<u64>,
    #[serde(default)]
    files: Option<Vec<TorrentFileEntry>>,
}

#[derive(serde::Deserialize)]
struct TorrentFileEntry {
    length: u64,
    path: Vec<serde_bytes::ByteBuf>,
}

fn parse_torrent_bytes(bytes: &[u8], source: &str) -> Result<SourcePreview, String> {
    let torrent: TorrentFile = serde_bencode::from_bytes(bytes)
        .map_err(|e| format!("Erro ao parsear bencode do torrent: {}", e))?;

    let torrent_name = torrent
        .info
        .name
        .as_ref()
        .and_then(|n| std::str::from_utf8(n).ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Torrent".to_string());

    let mut files = Vec::new();
    let mut total_size = 0u64;

    if let Some(file_list) = &torrent.info.files {
        for (idx, entry) in file_list.iter().enumerate() {
            let path_parts = entry
                .path
                .iter()
                .filter_map(|part| std::str::from_utf8(part).ok().map(|s| s.to_string()))
                .collect::<Vec<_>>();
            let filename = path_parts.join("/");
            total_size += entry.length;
            files.push(FilePreviewEntry {
                name: filename,
                size: entry.length,
                index: idx,
            });
        }
    } else if let Some(length) = torrent.info.length {
        total_size = length;
        files.push(FilePreviewEntry {
            name: torrent_name.clone(),
            size: length,
            index: 0,
        });
    }

    Ok(SourcePreview {
        source_type: "torrent".to_string(),
        total_size,
        file_count: files.len(),
        files,
        source: source.to_string(),
        name: torrent_name,
        supports_ranges: false,
    })
}

#[tauri::command]
pub async fn scan_source(source: String) -> Result<SourcePreview, String> {
    if looks_like_torrent_source(&source) {
        scan_torrent(&source).await
    } else if source.starts_with("http:") || source.starts_with("https:") {
        scan_http(&source).await
    } else {
        scan_torrent(&source).await
    }
}
