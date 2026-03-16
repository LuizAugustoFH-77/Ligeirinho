# Benchmark de Torrent

O script `scripts/benchmark_torrent.ps1` amostra o `jobs.json` persistido pelo app e gera um relatorio JSON em `benchmarks/`.

Uso basico:

```powershell
npm run benchmark:torrent
```

Com parametros:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/benchmark_torrent.ps1 -JobId "torrent-..." -DurationSeconds 90 -SampleIntervalMs 1000
```

Fluxo recomendado para comparar com outro cliente:

1. Use o mesmo torrent e a mesma rede.
2. Inicie o download no Ligeirinho.
3. Rode o benchmark por uma janela fixa, por exemplo `60` ou `90` segundos.
4. Salve o relatorio gerado.
5. Repita a mesma janela temporal no outro cliente.
6. Compare:
   - `average_download_speed_bytes`
   - `peak_download_speed_bytes`
   - `average_live_peers`
   - `time_to_metadata_ms`
   - `time_to_first_payload_ms`
   - `final_diagnostic`

Comparador automatizado:

```powershell
npm run benchmark:torrent:compare -- -PrimaryReport ".\benchmarks\torrent-benchmark-ligeirinho.json" -ComparisonReport ".\benchmarks\torrent-benchmark-fdm.json" -ComparisonLabel "FDM"
```

O comparador gera um terceiro JSON em `benchmarks/` com deltas percentuais entre as duas execucoes. Isso permite repetir sempre a mesma janela de amostragem e guardar um historico objetivo das mudancas de throughput.
