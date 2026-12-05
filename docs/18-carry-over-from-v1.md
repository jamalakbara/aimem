# 18 — Yang dibawa dari v1

> Status: v0.2, disetujui 2026-12-05 (D49). v1 adalah notebook berbasis markdown di git (branch `main`). v2 berbeda pada penyimpanan (database hosted) dan pengisian (otomatis). Dokumen ini mencatat apa yang layak dipakai ulang. **Jangan menyalin kode tanpa menilai ulang**; mulai dari dokumen dan evaluasi, bukan kode (Q12).

## 1. Cara mengambil dari v1
Semua file v1 ada di `main`. Dari branch `development`:

```bash
git show main:docs/15-retrieval-and-rag.md          # baca satu file
git show main:fixtures/evals/medium.yaml            # baca fixture
git checkout main -- docs/03-spec-file-format.md    # ambil satu file ke branch ini (lalu adaptasi)
git ls-tree -r --name-only main | less              # jelajah isi v1
```

## 2. Dipakai ulang atau diadaptasi

| Dari v1 (`main`) | Dipakai untuk | Perlakuan |
|------------------|---------------|-----------|
| `docs/15-retrieval-and-rag.md` | Retrieval hybrid: BM25 + embedding, chunking, fusi, boost, hasil evaluasi | Adaptasi ke 05; **normalisasi skor kemiripan di kumpulan kandidat** (cosine model nyata menyempit) adalah temuan penting |
| `fixtures/evals/*.yaml`, `fixtures/evals/results/*.json`, `scripts/compare-models.mjs` | Pola harness evaluasi retrieval dan perbandingan model embedding | Pelajari strukturnya; v2 butuh replay set baru (13) |
| Hasil perbandingan model embedding (di doc 15) | Pilihan model embedding multibahasa lokal | Verifikasi ulang pada data v2 |
| `docs/03-spec-file-format.md` | Ide tipe record, status, trust, supersede | Adaptasi ke 03 (v2 memakai DB, bukan file) |
| `docs/09-security-and-privacy.md` | Pemikiran ancaman, secret, "memory sebagai data" | Adaptasi ke 10; tambah aspek hosted/multi-tenant |
| `docs/05-mcp-server.md`, paket `packages/mcp` | Bentuk tool MCP | Adaptasi ke 05 §5 |
| `docs/07-sync-and-concurrency.md`, `docs/21-m3-team-mode-plan.md`, paket `packages/server` (klaim, SSE) | Klaim tugas, konkurensi | Adaptasi ke 09; penyimpanan berbeda |
| `docs/08-init-and-adopt.md`, `docs/22-m4-adopt-plan.md`, `docs/16-connectors-and-ingestion.md`, `docs/23-m4b-connectors-plan.md` | Impor proyek berjalan, konektor dokumen (docx/pdf/sheets) | Rujukan untuk M7 |
| `docs/17-claude-code-build-playbook.md`, `AGENTS.md` | Cara kerja: rencana dulu, satu irisan per PR, tes dulu, handoff | Disarikan ke 19 |
| `docs/12-testing-strategy.md` | Strategi uji | Rujukan untuk 17 §5 |

## 3. Tidak dibawa
| Dari v1 | Alasan |
|---------|--------|
| Penyimpanan markdown di `.aimem/` sebagai sumber kebenaran | Keputusan D4 |
| Sinkronisasi lewat git | Diganti layanan hosted (D5) |
| Pengisian manual (`aimem decide/remember`) sebagai jalur utama | Penyebab utama "tidak mencatat"; kini jalur pelengkap saja |
| Viewer web v1 | Bergantung pada store file; UI v2 dirancang ulang (M8) |
| Fixture dengan isi nyata | Fixture v2 harus sintetis (19) |

## 4. Pelajaran dari v1 yang membentuk v2
- Agent sering tidak mencatat hal penting walau diinstruksikan → penangkapan otomatis (04).
- Pencarian leksikal saja gagal pada parafrase dan lintas bahasa → hybrid retrieval (05).
- Tanpa evaluasi, setiap perubahan ranking hanya tebakan → evaluasi lebih dulu (13).
- Memory diperlakukan sebagai data, bukan instruksi (10 §4).
