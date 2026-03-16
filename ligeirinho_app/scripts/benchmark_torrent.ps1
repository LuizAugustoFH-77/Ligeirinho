param(
    [string]$JobId = "",
    [int]$DurationSeconds = 60,
    [int]$SampleIntervalMs = 1000,
    [string]$JobsFile = ""
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($JobsFile)) {
    $JobsFile = Join-Path $env:LOCALAPPDATA "com.tauri.dev\jobs.json"
}

if (-not (Test-Path $JobsFile)) {
    Write-Warning "Arquivo de jobs nao encontrado em $JobsFile. Rode o app e inicie ao menos um torrent antes do benchmark."
    exit 0
}

$workspace = Split-Path -Parent $PSScriptRoot
$benchmarksDir = Join-Path $workspace "benchmarks"
New-Item -ItemType Directory -Force -Path $benchmarksDir | Out-Null

function Get-LatestTorrentJob {
    param([string]$Path, [string]$WantedJobId)

    $jobs = Get-Content -Raw -Path $Path | ConvertFrom-Json
    $torrentJobs = @($jobs | Where-Object { $_.job_type -eq "torrent" })

    if ($WantedJobId) {
        return $torrentJobs | Where-Object { $_.id -eq $WantedJobId } | Select-Object -First 1
    }

    return $torrentJobs |
        Sort-Object -Property updated_at -Descending |
        Select-Object -First 1
}

function Measure-Average {
    param([double[]]$Values)
    if (-not $Values -or $Values.Count -eq 0) { return 0.0 }
    return ($Values | Measure-Object -Average).Average
}

function Measure-Maximum {
    param([double[]]$Values)
    if (-not $Values -or $Values.Count -eq 0) { return 0.0 }
    return ($Values | Measure-Object -Maximum).Maximum
}

$selectedJob = Get-LatestTorrentJob -Path $JobsFile -WantedJobId $JobId
if (-not $selectedJob) {
    Write-Warning "Nenhum job de torrent encontrado no arquivo de jobs."
    exit 0
}

Write-Host "Benchmarkando job $($selectedJob.id) - $($selectedJob.name)"
Write-Host "Amostrando por $DurationSeconds segundos em $SampleIntervalMs ms"

$samples = New-Object System.Collections.Generic.List[object]
$startedAt = Get-Date
$finishAt = $startedAt.AddSeconds($DurationSeconds)

while ((Get-Date) -lt $finishAt) {
    $job = Get-LatestTorrentJob -Path $JobsFile -WantedJobId $selectedJob.id
    if (-not $job) {
        Write-Warning "Job nao encontrado durante a amostragem; encerrando."
        break
    }

    $samples.Add([pscustomobject]@{
        at = (Get-Date).ToString("o")
        state = $job.state
        downloaded_bytes = [double]$job.downloaded_bytes
        total_bytes = [double]$job.total_bytes
        peers = [int]$job.peers
        queued_peers = [int]$job.queued_peers
        connecting_peers = [int]$job.connecting_peers
        seen_peers = [int]$job.seen_peers
        dead_peers = [int]$job.dead_peers
        download_speed = [double]$job.download_speed
        upload_speed = [double]$job.upload_speed
        download_speed_5s = [double]$job.download_speed_5s
        download_speed_30s = [double]$job.download_speed_30s
        peak_download_speed = [double]$job.peak_download_speed
        diagnostic_code = [string]$job.diagnostic_code
        status_detail = [string]$job.status_detail
        time_to_metadata_ms = $job.time_to_metadata_ms
        time_to_first_payload_ms = $job.time_to_first_payload_ms
        average_piece_download_ms = $job.average_piece_download_ms
    }) | Out-Null

    Start-Sleep -Milliseconds $SampleIntervalMs
}

$downloadSpeeds = @($samples | ForEach-Object { $_.download_speed })
$avg5s = @($samples | ForEach-Object { $_.download_speed_5s })
$avg30s = @($samples | ForEach-Object { $_.download_speed_30s })
$peers = @($samples | ForEach-Object { $_.peers })

$report = [pscustomobject]@{
    generated_at = (Get-Date).ToString("o")
    job_id = $selectedJob.id
    name = $selectedJob.name
    source = $selectedJob.source
    duration_seconds = $DurationSeconds
    sample_interval_ms = $SampleIntervalMs
    jobs_file = $JobsFile
    summary = [pscustomobject]@{
        average_download_speed_bytes = [math]::Round((Measure-Average $downloadSpeeds), 2)
        peak_download_speed_bytes = [math]::Round((Measure-Maximum $downloadSpeeds), 2)
        average_download_speed_5s_bytes = [math]::Round((Measure-Average $avg5s), 2)
        average_download_speed_30s_bytes = [math]::Round((Measure-Average $avg30s), 2)
        average_live_peers = [math]::Round((Measure-Average $peers), 2)
        final_state = if ($samples.Count -gt 0) { $samples[$samples.Count - 1].state } else { $selectedJob.state }
        final_diagnostic = if ($samples.Count -gt 0) { $samples[$samples.Count - 1].diagnostic_code } else { $selectedJob.diagnostic_code }
        time_to_metadata_ms = $selectedJob.time_to_metadata_ms
        time_to_first_payload_ms = $selectedJob.time_to_first_payload_ms
        average_piece_download_ms = $selectedJob.average_piece_download_ms
    }
    samples = $samples
}

$timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
$safeJobId = ($selectedJob.id -replace "[^a-zA-Z0-9_-]", "_")
$reportPath = Join-Path $benchmarksDir "torrent-benchmark-$safeJobId-$timestamp.json"
$report | ConvertTo-Json -Depth 6 | Set-Content -Path $reportPath -Encoding UTF8

Write-Host ""
Write-Host "Resumo:"
Write-Host "  Velocidade media: $([math]::Round($report.summary.average_download_speed_bytes / 1MB, 2)) MiB/s"
Write-Host "  Pico: $([math]::Round($report.summary.peak_download_speed_bytes / 1MB, 2)) MiB/s"
Write-Host "  Media 5s: $([math]::Round($report.summary.average_download_speed_5s_bytes / 1MB, 2)) MiB/s"
Write-Host "  Media 30s: $([math]::Round($report.summary.average_download_speed_30s_bytes / 1MB, 2)) MiB/s"
Write-Host "  Peers medios: $($report.summary.average_live_peers)"
Write-Host "  Estado final: $($report.summary.final_state)"
Write-Host "  Diagnostico final: $($report.summary.final_diagnostic)"
Write-Host "  Relatorio salvo em: $reportPath"
