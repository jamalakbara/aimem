# 02 — Arsitektur

> Status: v0.2, disetujui 2026-12-05 (D49)

## 1. Gambaran

```
 DEVICE PENGGUNA                                        LAYANAN aimem (hosted)
┌───────────────────────────────────────┐        ┌────────────────────────────────────────┐
│ Claude Code ──hooks──┐                │        │ API (auth, workspace, izin)            │
│ Codex ──hook/log─────┤                │        │   │                                    │
│                      ▼                │  HTTPS │   ├─ Ingest queue ─► Extractor workers │
│  aimem-hook (klien tipis, fail-open)  │◄──────►│   │       (LLMProvider, dedupe/merge)  │
│        │  tulis        ▲ baca         │        │   ├─ Retrieval (lexical+vektor+filter) │
│        ▼               │              │        │   ├─ Lifecycle jobs (stale, konsolidasi)│
│   Spool (JSONL) ──► aimemd (daemon)   │        │   └─ Audit log                         │
│                      │ unggah+retry   │        │                                        │
│   Cache baca lokal ◄─┘ sinkron        │        │ Storage: Postgres(+vektor) │ object store│
│                                       │        │          (record, indeks)  │ (transkrip  │
│ MCP server (stdio) ─► API             │        │                            │  sementara) │
└───────────────────────────────────────┘        │ Web UI (inbox review, kelola, ekspor)  │
                                                 └────────────────────────────────────────┘
```

## 2. Komponen

| Komponen | Tempat | Tugas | Catatan |
|----------|--------|-------|---------|
| **aimem-hook** | Device | Dipanggil hook agent. Membaca cache lokal untuk injeksi, menambah event ke spool. | **Tanpa jaringan**, singkat, selalu exit sukses (11) |
| **aimemd** | Device | Memantau file transkrip agent, mengunggah spool, mengisi cache baca (briefing, record, indeks FTS) secara asinkron. | Jaring pengaman bila hook tidak jalan |
| **MCP server** | Device (stdio) | Menyediakan tool `aimem_*` ke agent, meneruskan ke API. | Satu implementasi untuk Claude dan Codex |
| **Adapter** | Device | Per agent: parser transkrip, pemasang konfigurasi hook/MCP. | Mengisolasi perubahan format agent (06) |
| **API** | Layanan | Auth, workspace, izin, CRUD record, ekspor, hapus. | |
| **Ingest + extractor** | Layanan | Menyaring ulang, mengekstrak, dedupe/merge, simpan. | Asinkron, idempoten (04) |
| **Retrieval** | Layanan | Hybrid search dan penyusunan briefing. | (05) |
| **Lifecycle jobs** | Layanan | Deteksi basi, peluruhan, konsolidasi. | (12) |
| **Web UI** | Layanan | Inbox review, edit/hapus, ekspor, pengaturan. | Tahap akhir (15) |

## 3. Alur data

**A. Capture (penulisan, tidak pernah menunggu server)**
1. Hook/daemon menangkap event atau delta transkrip → saring secret lokal → tulis ke spool.
2. `aimemd` mengunggah spool ke API (retry, idempotency key).
3. Ingest menyaring ulang, memotong potongan, memanggil LLM, mendapat kandidat.
4. Dedupe/merge terhadap record ada → simpan record + evidence + versi.
5. Indeks (lexical + embedding) diperbarui.

**B. Injection (hook hanya membaca lokal; tanpa jaringan)**
0. `aimemd` mengisi cache lokal secara asinkron: briefing per workspace (disusun server dengan retrieval hybrid) dan salinan record yang boleh dilihat pengguna beserta indeks leksikal (SQLite FTS).
1. `SessionStart`: hook membaca briefing dari cache dan menyuntikkannya.
2. `UserPromptSubmit`: hook menjalankan pencarian **leksikal lokal** pada cache → menyuntik bila skor cukup.
3. Pencarian vektor/hybrid penuh hanya lewat tool MCP (`aimem_context`, `aimem_search`) yang memanggil server; **tidak pernah di jalur hook**.

**C. Tulis eksplisit**: `aimem_remember`/`aimem_correct` lewat MCP atau CLI → API → record dengan `source_kind=manual` dan trust tinggi.

## 4. Mode deployment

| Mode | Untuk | Catatan |
|------|-------|---------|
| **Hosted** | Produk, solo dan tim | Keputusan utama. Layanan dijalankan kita. |
| **Lokal (dev)** | Prototipe M1 dan pengembangan | Program yang sama dengan SQLite, tanpa server terpisah. Bukan produk akhir; menjaga loop inti bisa dibuktikan sebelum membangun layanan penuh. |
| Self-hosted | Pelanggan sensitif | Belum direncanakan. Desain tidak boleh menutup kemungkinannya (config via env, tanpa asumsi penyedia cloud tertentu). |

## 5. Batas dan aturan dependensi
- **Adapter** adalah satu-satunya tempat yang tahu format agent. Core hanya melihat `SessionEvent` internal.
- **LLMProvider** adalah satu-satunya tempat yang tahu API LLM tertentu.
- **Store** diakses lewat antarmuka repositori; SQLite (lokal) dan Postgres (hosted) mengimplementasikannya.
- Hook tidak boleh mengimpor logika berat (mulai cepat; dependensi minimal).
- Semua efek samping (jaringan, disk, waktu, LLM) diinjeksikan agar bisa diuji.

## 6. Model kegagalan
| Kegagalan | Perilaku |
|-----------|----------|
| Server mati/lambat | Hook tidak terpengaruh (hanya membaca cache lokal dan menulis spool); daemon mencoba ulang dengan backoff |
| LLM provider gagal | Item tetap di antrean ingest, dicoba ulang dengan backoff; tidak hilang |
| Daemon mati | Hook tetap menulis spool; saat daemon hidup lagi ia mengunggah dan memindai transkrip yang terlewat |
| Hook tidak jalan (crash/kill) | Daemon menemukan delta dari file transkrip |
| Format transkrip berubah | Adapter gagal terkontrol, dilaporkan lewat `doctor`, tes kontrak adapter gagal di CI |
