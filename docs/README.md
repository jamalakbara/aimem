# aimem v2 — dokumentasi desain

> Status: **v0.2, disetujui pemilik produk 2026-12-05** (D49). Branch `development`. Kode dan dokumen aimem v1 (notebook berbasis markdown di git) masih ada di branch `main`; lihat [18](18-carry-over-from-v1.md).

## Ringkasan satu halaman

**aimem** adalah layanan *memory* untuk agent coding (Claude Code, Codex) dan proyek apa pun, kode maupun non-kode. Tujuannya: konteks penting dari sebuah proyek tetap ada saat pindah device, pindah agent, atau berganti orang.

Perbedaan utama dari v1:

| | v1 | v2 |
|---|---|---|
| Pengisian memory | Manual: agent atau manusia menjalankan `aimem decide/remember` | **Otomatis**: hook dan daemon menangkap sesi, LLM mengekstrak catatan |
| Sumber kebenaran | File markdown di git | **Database di layanan hosted** (ekspor terbuka selalu tersedia) |
| Lingkup | Repo git | **Workspace** (kode, non-kode, atau campuran) |
| Pemakaian | Solo/tim kecil via git | Solo **dan** tim, lewat layanan |

Prinsip: otomatis dulu, **gagal tanpa memblokir agent** (fail-open), pengguna selalu bisa melihat/mengoreksi/menghapus, data bisa diekspor, tidak terkunci pada satu agent atau satu penyedia LLM.

Loop inti: **tangkap → ekstrak → simpan → suntikkan kembali.** Seluruh rencana bergantung pada pembuktian bahwa loop ini membuat agent lebih baik ([13](13-evaluation.md)).

## Indeks

| # | Dokumen | Isi |
|---|---------|-----|
| 00 | [Visi dan cakupan](00-vision-and-scope.md) | Masalah, tujuan, bukan-tujuan, pengguna, pembeda |
| 01 | [Konsep dan glosarium](01-concepts-and-glossary.md) | Istilah yang dipakai di semua dokumen |
| 02 | [Arsitektur](02-architecture.md) | Komponen, alur data, mode deployment |
| 03 | [Model data](03-data-model.md) | **Kontrak**: skema record, status, trust, entitas |
| 04 | [Capture dan ekstraksi](04-capture-and-extraction.md) | Hook, daemon, penyaringan, pipeline ekstraksi |
| 05 | [Injeksi dan retrieval](05-injection-and-retrieval.md) | Briefing, per-prompt, tool MCP, peringkat |
| 06 | [Adapter agent](06-agent-adapters.md) | Claude Code, Codex, matriks kemampuan |
| 07 | [Penyedia LLM dan biaya](07-llm-providers-and-cost.md) | Antarmuka provider, pilihan, kontrol biaya, retensi transkrip |
| 08 | [Workspace dan proyek](08-workspaces-and-projects.md) | Identitas workspace, non-kode, proyek baru/berjalan |
| 09 | [Tim dan sinkronisasi](09-team-and-sync.md) | Akun, peran, cakupan, klaim, konkurensi |
| 10 | [Keamanan dan privasi](10-security-and-privacy.md) | Ancaman, kontrol, penghapusan, aspek hukum |
| 11 | [Keandalan dan performa](11-reliability-and-performance.md) | Anggaran waktu hook, spool, offline, uji kekacauan |
| 12 | [Siklus hidup memory](12-memory-lifecycle.md) | Basi, meluruh, konsolidasi, supersede |
| 13 | [Evaluasi](13-evaluation.md) | Harness replay, metrik, gerbang lanjut/berhenti |
| 14 | [Kontrol pengguna dan UX](14-user-control-and-ux.md) | Instalasi, incognito, inbox review, perintah |
| 15 | [Roadmap](15-roadmap-and-milestones.md) | Milestone, kriteria selesai, gerbang |
| 16 | [Keputusan dan pertanyaan terbuka](16-decisions-and-open-questions.md) | Yang sudah diputuskan dan yang belum |
| 17 | [Tech stack dan struktur repo](17-tech-stack-and-repo-layout.md) | **Rust** (D34), struktur crate, aturan dependensi; pustaka diverifikasi di M0 |
| 18 | [Yang dibawa dari v1](18-carry-over-from-v1.md) | Apa yang dipakai ulang, diadaptasi, dibuang |
| 19 | [Kesepakatan kerja](19-working-agreements.md) | Aturan membangun v2 |

## Cara membaca
- Mulai dari 00, 02, 03, lalu 15 dan 16.
- Dokumen 03 adalah kontrak: jangan menambah field, status, atau tipe tanpa mengubah dokumen itu.
- Angka dan ambang yang berlabel *usulan* adalah titik awal untuk disetel lewat evaluasi (13), bukan keputusan.
- Daftar keputusan bertanggal ada di 16 (D1–D54); pertanyaan yang masih terbuka juga di 16 §3.

## Perubahan v0.1 → v0.2 (2026-12-04)
| Area | Perubahan | Rujukan |
|------|-----------|---------|
| Capture | Hook jalur utama, daemon cadangan; idempotensi `turn_key` (rantai hash SHA-256) | D10, 04 §1, 03 §6 |
| Injeksi | Hook tidak menyentuh jaringan; baca cache lokal (FTS); vektor hanya di server via MCP | D11, 05 |
| Kepercayaan | `auto` butuh bukti dari turn pengguna; penjaga gema; tulis MCP oleh agent dibatasi (`proposed` + `proposal`) | D19–D20, D25, 03, 04 |
| Kontrak 03 | `scope ∈ {workspace, personal, private}`, `session.visibility`, `rejection`, `proposal`, skema `ingest_item`/`audit_event` | D17, D25, 03 |
| Agent | Codex punya hook (terverifikasi sebagian); format transkrip tidak stabil | 06 |
| Bahasa | **Rust** untuk seluruh proyek; kontrak netral bahasa; prompt ekstraktor sebagai file data | D34–D35, 17 |
| Evaluasi | Aturan G1 (≥ 3 run, judge lintas keluarga), kriteria biaya, ablation M1, gerbang GX dan GU | D13, D21–D23, D27, 13 |
| GU | Kriteria berupa angka (13 §4.3); n < 3 berlabel "bukti awal" dan hanya membuka M5 terbatas | D39–D41, 13, 15 |
| Jadwal | Irisan mingguan M0–M1, N = 6 minggu, anggaran eval dan API US$100 (berhenti di 80%), pemicu tinjau ulang terukur | D29, D32, D35, 15 |
