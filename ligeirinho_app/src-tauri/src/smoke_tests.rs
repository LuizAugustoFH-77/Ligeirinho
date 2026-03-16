use crate::scanner;
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, Session, SessionOptions};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn unique_temp_dir() -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("ligeirinho-smoke-{stamp}"));
    fs::create_dir_all(&dir).expect("failed to create smoke output dir");
    dir.to_string_lossy().to_string()
}

#[tokio::test]
#[ignore = "manual torrent smoke; set LIGEIRINHO_TORRENT_FILE to a local .torrent path"]
async fn manual_torrent_smoke() {
    let torrent_file =
        std::env::var("LIGEIRINHO_TORRENT_FILE").expect("missing LIGEIRINHO_TORRENT_FILE");
    assert!(Path::new(&torrent_file).exists(), "torrent file not found");

    let preview = scanner::scan_source(torrent_file.clone())
        .await
        .expect("scan_source failed");
    assert_eq!(preview.source_type, "torrent");
    assert!(preview.file_count > 0, "preview should list torrent files");
    let output_dir = unique_temp_dir();

    let session = Session::new_with_opts(
        output_dir.clone().into(),
        SessionOptions {
            fastresume: true,
            ..Default::default()
        },
    )
    .await
    .expect("failed to create librqbit session");

    let torrent_bytes = fs::read(&torrent_file).expect("failed to read torrent file");
    let response = session
        .add_torrent(
            AddTorrent::from_bytes(torrent_bytes),
            Some(AddTorrentOptions::default()),
        )
        .await
        .expect("failed to add torrent to librqbit");

    let (torrent_id, handle) = match response {
        AddTorrentResponse::Added(id, handle) => (id, handle),
        AddTorrentResponse::AlreadyManaged(_, _) => {
            panic!("torrent unexpectedly already managed")
        }
        AddTorrentResponse::ListOnly(_) => {
            panic!("torrent unexpectedly added as list-only")
        }
    };

    tokio::time::sleep(Duration::from_secs(3)).await;

    let stored = handle.stats();
    assert!(
        matches!(
            stored.state,
            librqbit::TorrentStatsState::Initializing
                | librqbit::TorrentStatsState::Live
                | librqbit::TorrentStatsState::Paused
        ),
        "unexpected state: {}",
        stored.state
    );
    session
        .delete(torrent_id.into(), false)
        .await
        .expect("failed to delete smoke torrent");
}
