param(
    [Parameter(Mandatory = $true)]
    [string]$PrimaryReport,
    [Parameter(Mandatory = $true)]
    [string]$ComparisonReport,
    [string]$PrimaryLabel = "Ligeirinho",
    [string]$ComparisonLabel = "Outro cliente"
)

$ErrorActionPreference = "Stop"

function Load-Report {
    param([string]$Path)

    if (-not (Test-Path $Path)) {
        throw "Relatorio nao encontrado: $Path"
    }

    return Get-Content -Raw -Path $Path | ConvertFrom-Json
}

function Percent-Delta {
    param([double]$BaseValue, [double]$ComparedValue)

    if ($BaseValue -eq 0) {
        return $null
    }

    return [math]::Round((($ComparedValue - $BaseValue) / $BaseValue) * 100, 2)
}

function To-Number {
    param($Value)

    if ($null -eq $Value) {
        return 0.0
    }

    return [double]$Value
}

$primary = Load-Report -Path $PrimaryReport
$comparison = Load-Report -Path $ComparisonReport

$result = [pscustomobject]@{
    generated_at = (Get-Date).ToString("o")
    primary_label = $PrimaryLabel
    comparison_label = $ComparisonLabel
    primary_report = $PrimaryReport
    comparison_report = $ComparisonReport
    comparison = [pscustomobject]@{
        average_download_speed_bytes = [pscustomobject]@{
            primary = [double]$primary.summary.average_download_speed_bytes
            comparison = [double]$comparison.summary.average_download_speed_bytes
            delta_percent = Percent-Delta -BaseValue ([double]$primary.summary.average_download_speed_bytes) -ComparedValue ([double]$comparison.summary.average_download_speed_bytes)
        }
        peak_download_speed_bytes = [pscustomobject]@{
            primary = [double]$primary.summary.peak_download_speed_bytes
            comparison = [double]$comparison.summary.peak_download_speed_bytes
            delta_percent = Percent-Delta -BaseValue ([double]$primary.summary.peak_download_speed_bytes) -ComparedValue ([double]$comparison.summary.peak_download_speed_bytes)
        }
        average_live_peers = [pscustomobject]@{
            primary = [double]$primary.summary.average_live_peers
            comparison = [double]$comparison.summary.average_live_peers
            delta_percent = Percent-Delta -BaseValue ([double]$primary.summary.average_live_peers) -ComparedValue ([double]$comparison.summary.average_live_peers)
        }
        time_to_metadata_ms = [pscustomobject]@{
            primary = $primary.summary.time_to_metadata_ms
            comparison = $comparison.summary.time_to_metadata_ms
            delta_percent = Percent-Delta -BaseValue (To-Number $primary.summary.time_to_metadata_ms) -ComparedValue (To-Number $comparison.summary.time_to_metadata_ms)
        }
        time_to_first_payload_ms = [pscustomobject]@{
            primary = $primary.summary.time_to_first_payload_ms
            comparison = $comparison.summary.time_to_first_payload_ms
            delta_percent = Percent-Delta -BaseValue (To-Number $primary.summary.time_to_first_payload_ms) -ComparedValue (To-Number $comparison.summary.time_to_first_payload_ms)
        }
        final_diagnostic = [pscustomobject]@{
            primary = $primary.summary.final_diagnostic
            comparison = $comparison.summary.final_diagnostic
        }
    }
}

$workspace = Split-Path -Parent $PSScriptRoot
$benchmarksDir = Join-Path $workspace "benchmarks"
New-Item -ItemType Directory -Force -Path $benchmarksDir | Out-Null

$timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
$outputPath = Join-Path $benchmarksDir "torrent-benchmark-compare-$timestamp.json"
$result | ConvertTo-Json -Depth 6 | Set-Content -Path $outputPath -Encoding UTF8

Write-Host ""
Write-Host "$PrimaryLabel vs $ComparisonLabel"
Write-Host "  Media: $([math]::Round($result.comparison.average_download_speed_bytes.primary / 1MB, 2)) MiB/s vs $([math]::Round($result.comparison.average_download_speed_bytes.comparison / 1MB, 2)) MiB/s"
Write-Host "  Pico: $([math]::Round($result.comparison.peak_download_speed_bytes.primary / 1MB, 2)) MiB/s vs $([math]::Round($result.comparison.peak_download_speed_bytes.comparison / 1MB, 2)) MiB/s"
Write-Host "  Peers medios: $($result.comparison.average_live_peers.primary) vs $($result.comparison.average_live_peers.comparison)"
Write-Host "  Diagnostico final: $($result.comparison.final_diagnostic.primary) vs $($result.comparison.final_diagnostic.comparison)"
Write-Host "  Comparativo salvo em: $outputPath"
