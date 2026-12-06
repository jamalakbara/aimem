# 17 — Tech stack dan struktur repo

> Status: v0.2, disetujui 2026-12-05 (D49) (2026-12-04). **Bahasa diputuskan: Rust untuk seluruh proyek (D34, Jalur B).** Hasil verifikasi pustaka M0 dicatat di §1.3 dan D59.

## 1. Stack

| Area | Pilihan | Catatan |
|------|---------|---------|
| Bahasa | **Rust** (toolchain stabil terbaru) | Satu bahasa untuk hook, daemon, CLI, MCP, server, eval |
| Workspace | Cargo workspace | Aturan dependensi antar-crate di §3 |
| Serialisasi dan skema | `serde` + `schemars` | JSON Schema dihasilkan dari tipe: kontrak netral bahasa (§1.1) |
| CLI | `clap` | |
| Server hosted | `tokio` + `axum` | Dipilih saat M5 |
| Klien HTTP (LLM, embedding) | `reqwest` (rustls) | Tidak ada SDK resmi untuk API LLM; dibungkus `LLMProvider` (07 §1) |
| DB lokal | `rusqlite` dengan SQLite bawaan (`bundled`) | **Terverifikasi M0 (2026-12-05):** FTS5 aktif pada `rusqlite` 0.43.0 bundled (SQLite 3.54.1), lihat 16 Q16 |
| DB hosted | Postgres + ekstensi vektor | Klien: `sqlx` atau `tokio-postgres`, dan crate `pgvector` (diverifikasi di §1.3; pilih klien di M5) |
| MCP | SDK Rust resmi (`rmcp`) | Kandidat utama M4 untuk stdio (§1.3). JSON-RPC stdio sendiri tetap cadangan |
| ID, hash | `ulid`; SHA-256 untuk `turn_key` dan `content_fingerprint` (03 §6) | |
| Antrean ingest | Antrean berbasis Postgres dulu | Hindari infrastruktur tambahan di awal |
| Object store | S3-kompatibel | Transkrip sementara |
| Lint/format | `rustfmt`, `clippy` (peringatan = gagal CI) | |
| Tes | `cargo test` (atau `nextest`), `insta` (snapshot), `proptest` (properti) | |
| Audit dependensi | `cargo-deny` / `cargo-audit` | Lisensi dan kerentanan |
| UI web (M8) | Ditentukan saat M8 | Bukan bagian prototipe |

Catatan kinerja hook: crate `aimem-hook` **tidak** boleh memakai `tokio` atau klien HTTP (hook tidak menyentuh jaringan, D11); memakai I/O sinkron, decoding JSON, adapter ringan, penyaringan lokal, dan SQLite. Ini menjaga start beberapa milidetik dan ukuran binary kecil. Ukur start dan ukuran di M0 (16 Q16). **Terukur 2026-12-05:** median ~3 ms, biner 2,3 MiB (`tools/hook-bench`).

### 1.1 Alasan memilih Rust, dan harganya
Dipilih (D34) karena:
- **Distribusi:** binary tunggal tanpa runtime; ini masalah pemasangan paling mungkin di GU.
- **Start cepat** untuk hook (anggaran ≤ 100 ms sangat longgar).
- **SQLite bawaan** menghilangkan ketidakpastian soal FTS5 di `node:sqlite`.
- **Satu bahasa** dengan tipe dibagi antar-komponen, dan `schemars` menghasilkan JSON Schema untuk kontrak.
- Cross-compile untuk Linux, macOS, dan Windows.

Harga yang disadari:
- **Kecepatan menuju G1:** kompilasi lebih lambat dan aturan ownership memperlambat siklus coba-ubah, padahal M0–M1 dibatasi 6 minggu (D32). Ditangani lewat irisan mingguan dan titik pemicu tinjau ulang (15).
- **Ekosistem LLM/eval lebih tipis:** klien API LLM ditulis sendiri; harness eval ditulis di Rust juga (crate `aimem-eval`).
- **Kompilasi gagal berulang** memakan waktu dan token agent; masuk dalam anggaran evaluasi dan pengembangan.
- **Pengaman peninjauan kode (D35).** Bila pemilik tidak membaca Rust dengan lancar (belum dikonfirmasi; **default aman: anggap belum**), setiap PR **ditinjau agent independen** (agent/model berbeda dari penulisnya, lintas keluarga bila memungkinkan), dibantu `clippy` tanpa peringatan, `proptest`, dan vektor uji JSON sebagai pengaman. Pemilik meninjau desain, diff ringkas, dan hasil tes/eval; bukan tiap baris. Peninjauan agent tidak menggantikan kriteria penerimaan manusia (hasil eval dan perilaku).
- **Iterasi cepat tanpa kompilasi ulang.** Hambatan terbesar menuju G1 adalah iterasi prompt ekstraktor dan harness eval, bukan kecepatan eksekusi. Maka prompt ekstraktor, skema keluaran, dan konfigurasi level penyaringan disimpan sebagai **file data berversi** (bukan kode) dan dimuat saat runtime; `aimem-eval` menerima versi prompt dan provider lewat flag. Mengubah prompt tidak butuh kompilasi ulang. Setiap hasil eval mencatat versi prompt (13 §3).
- **Titik pemicu tinjau ulang yang terukur** ada di 15 (median start hook < 20 ms dengan FTS5, CI hijau, irisan minggu 1 selesai dalam satu minggu).

### 1.2 Kontrak tetap netral bahasa
Walau seluruhnya Rust, kontrak antar-komponen tidak boleh bergantung pada tipe Rust, agar komponen bisa diganti atau diuji dari bahasa lain:
- Skema 03 diekspor sebagai **JSON Schema** (`schemars`), dan skema itu yang menjadi acuan di dokumen/tes.
- Format spool (JSONL), `turn_key`, dan normalisasi teks (03 §6) punya **vektor uji berupa data JSON**, bukan hanya tes Rust.
- Protokol hook (stdin JSON → stdout) dan API HTTP terdokumentasi terpisah dari kode.

### 1.3 Verifikasi pustaka M0 (D59)

- **MCP.** SDK resmi `rmcp` menyediakan transport stdio (`transport-io`), registrasi tool, dan contoh server di Tokio. Ini mencakup kebutuhan protokol `aimem-mcp`. Uji handshake, daftar tool, dan pemanggilan tool dari Claude Code dan Codex di M4. [Dokumentasi SDK](https://rust.sdk.modelcontextprotocol.io/) · [Contoh upstream](https://github.com/modelcontextprotocol/rust-sdk)
- **Postgres.** Crate `pgvector` menyediakan tipe `Vector` untuk SQLx dan Rust-Postgres. Ekstensi Postgres mendukung jarak kosinus dan indeks HNSW. Pilih klien dan uji migrasi, round-trip vektor, dan kueri berfilter workspace di M5. [Crate Rust](https://github.com/pgvector/pgvector-rust) · [Ekstensi Postgres](https://github.com/pgvector/pgvector)
- Verifikasi M0 memakai dokumentasi dan contoh upstream. Integrasi dan versi dependensi ditetapkan saat implementasi M4/M5.

## 2. Struktur repo (usulan)

```
crates/
  aimem-schema/     Tipe dan skema (record, event, API), JSON Schema      — tanpa dependensi internal
  aimem-redact/     Penyaringan lokal yang dipakai bersama hook dan core
  aimem-core/       Logika: ekstraksi, dedupe/merge, retrieval, lifecycle
  aimem-providers/  LLMProvider, EmbeddingProvider (penyedia konkret)
  aimem-store/      Trait repositori + implementasi SQLite/Postgres
  aimem-adapters/   claude_code/, codex/ (pembaca delta, installer, kemampuan)
  aimem-hook/       Biner hook (sinkron, tanpa jaringan, fail-open)
  aimemd/           Daemon (pemantau transkrip, spool uploader, pengisi cache)
  aimem-mcp/        MCP server (stdio → API/core)
  aimem/            CLI `aimem`
  aimem-server/     API hosted, worker ekstraksi, job lifecycle (M5)
  aimem-eval/       Harness replay dan metrik
tools/              Alat pengembangan, bukan produksi (mis. `hook-bench`)
scripts/            Skrip CI (mis. `check-deps.sh`, aturan §3), pemeriksaan manual (`hook-probe/`, 06 §5.1), alat eval (`eval/`)
prompts/            Prompt ekstraktor dan judge sebagai file data berversi (D35, D54)
fixtures/           Fixture SINTETIS (adapter, eval, vektor uji kontrak); tanpa data nyata
docs/
```
Aplikasi web (M8) ditempatkan terpisah saat tiba waktunya.

## 3. Aturan dependensi
- `aimem-schema` tidak bergantung pada crate internal lain.
- `aimem-core` bergantung pada `aimem-schema` dan **trait** (provider, store), bukan implementasi konkret.
- `aimem-adapters` hanya bergantung pada `aimem-schema`. Hanya adapter yang mengetahui format agent.
- `aimem-hook` bergantung pada `aimem-schema`, `aimem-adapters` (format agent), dan pembaca cache/spool tipis; **tidak** mengimpor `aimem-core`, `tokio`, atau klien HTTP.
- `aimemd`, `aimem-mcp`, `aimem`, `aimem-server` merakit implementasi konkret.
- `aimem-eval` boleh memakai `aimem-core`, `aimem-adapters`, dan `aimem-providers`; tidak dipakai produksi. Ia satu-satunya tempat yang menjalankan proses agent dan memanggil API berbayar untuk eval (perlu persetujuan, AGENTS.md).
- Semua efek samping (jaringan, disk, waktu, LLM, proses) diinjeksikan lewat trait agar dapat diuji.

## 4. Konvensi
- `unsafe` dilarang kecuali ada alasan tertulis dan tes; `clippy` tanpa peringatan; `rustfmt` wajib.
- Antarmuka, nama tipe, kode, dan pesan CLI dalam bahasa Inggris; dokumen dalam Bahasa Indonesia (Q14).
- Tipe di `aimem-schema` mengikuti 03 persis; perubahan skema memerlukan perubahan 03 di PR yang sama.
- Migrasi database berversi dan dapat diulang; ekspor tidak boleh rusak oleh migrasi.
- `--json` dan kode keluar CLI adalah kontrak setelah M2.
- Dependensi baru ditinjau (lisensi, pemeliharaan, ukuran); `aimem-hook` dijaga seminimal mungkin.

## 5. Pengujian (ringkas; rinci menyusul saat M0)
| Lapisan | Pendekatan |
|---------|------------|
| Adapter | Tes kontrak dengan fixture transkrip **sintetis** per versi agent |
| `turn_key`, normalisasi, spool | `proptest` + vektor uji JSON lintas bahasa |
| Ekstraksi/retrieval | Harness eval (13) dengan provider tiruan untuk tes cepat; provider nyata untuk eval |
| Hook/daemon | Uji kekacauan (11 §7); ukur start dan ukuran binary |
| Server | Tes isolasi tenant otomatis (10 §2), tes idempotensi ingest |
| Snapshot | `insta` untuk keluaran hook/briefing dan format status |

## 6. Rilis dan lingkungan
Biner dirilis per OS (Linux, macOS, Windows) dengan checksum dan penandatanganan bila tersedia; target instalasi satu perintah (14 §2). Lingkungan hosted ditetapkan di M5 (Q3, Q6, Q8).
