# 08 — Workspace dan proyek

> Status: v0.2, disetujui 2026-12-05 (D49). Unit utama adalah **workspace**, bukan repo, agar proyek non-kode tercakup.

## 1. Apa itu workspace
Sebuah proyek dengan memory sendiri, anggota, konfigurasi (retensi, provider, aturan pengecualian), dan batas isolasi. Jenisnya: `code`, `non-code`, `mixed` (hanya memengaruhi default: mis. proyek `code` memakai `paths`/`commit_sha`, `non-code` memakai tag/topik/sumber).

Setiap anggota juga punya **workspace pribadi** implisit untuk record `scope=personal`. Isinya **hanya `preference`** yang netral proyek (tanpa nama proyek, path, atau klien), disertakan dalam briefing semua workspace anggota itu. Evidence-nya tetap terkunci di workspace asal (03 §2.4).

## 2. Menentukan workspace untuk sebuah sesi
Urutan resolusi (yang pertama cocok dipakai):

| # | Sumber | Catatan |
|---|--------|---------|
| 1 | Variabel `AIMEM_WORKSPACE` | Override eksplisit |
| 2 | **File penunjuk** kecil di folder proyek (mis. `.aimem.json`, berisi hanya `workspace_id`) | Bukan memory; aman di-commit atau tidak; tahan terhadap perubahan nama folder dan beda path antar device |
| 3 | **Sidik jari git remote** (URL remote yang dinormalisasi) cocok dengan sidik jari workspace | Otomatis untuk repo; menangani clone di path berbeda |
| 4 | Tabel pemetaan lokal `path → workspace` | Untuk folder non-git |
| 5 | Tidak terselesaikan | Capture ditahan di spool; pengguna diminta memilih/membuat workspace (`aimem use`), lalu spool dilepas |

Kasus khusus:
| Kasus | Penanganan |
|-------|------------|
| Monorepo | Pemetaan subfolder → workspace yang berbeda atau satu workspace dengan tag per paket |
| Fork | Workspace dapat punya beberapa sidik jari remote |
| Folder dipindah/diganti nama | File penunjuk atau sidik jari tetap cocok |
| Folder yang sama dipakai dua workspace | Tidak didukung; pengguna memilih satu |
| Proyek tanpa folder (mis. riset di banyak tempat) | Workspace bernama; sesi di folder mana pun dapat dilampirkan lewat `aimem use <nama>` |

## 3. Proyek non-kode
- Tidak ada asumsi repo, path, atau commit. `paths` dan `commit_sha` opsional dan kosong.
- Sumber non-agent masuk lewat jalur **impor** (dokumen, catatan, tautan) ke workspace yang sama (§5).
- Deteksi basi berbasis waktu (kelas TTL) lebih dominan daripada berbasis file (12).
- Tipe record yang sama; pedoman ekstraksi menyesuaikan (keputusan riset, sumber yang dipakai/ditolak, definisi istilah sebagai `fact`).

## 4. Proyek baru (greenfield)
1. `aimem init` membuat/menghubungkan workspace dan memasang hook + MCP (14).
2. Memory terisi otomatis dari sesi. Tidak ada langkah manual.
3. Opsional: tulis satu `overview` awal (tujuan, batasan, konvensi) lewat `aimem_remember`.

## 5. Proyek berjalan (brownfield)
Memakai pipeline yang sama dengan capture; hanya sumbernya berbeda. Semua hasil impor masuk sebagai `trust=unverified`, `source_kind=import`, dengan evidence ke sumbernya.

| Sumber | Yang diambil | Catatan |
|--------|--------------|---------|
| Riwayat git | Commit besar, merge, revert, pesan yang memuat alasan | Hanya proyek kode |
| Dokumen | README, ADR, dokumen desain, `AGENTS.md`/`CLAUDE.md` yang ada | |
| Transkrip lama di disk | `~/.claude/projects`, log Codex | Diproses seperti capture biasa, dengan tanggal asli |
| Issue/PR | Diskusi keputusan | Opsional, perlu token akses |
| Unggahan dokumen (non-kode) | Isi dokumen | Format didukung ditentukan kemudian |

Aturan impor:
- **Estimasi biaya dan dry-run dulu** (jumlah potongan, token perkiraan); jalankan setelah disetujui.
- **Inkremental**: kursor per sumber (commit/offset/hash); menjalankan ulang hanya memproses yang baru.
- **Hasil adalah hipotesis**: masuk inbox review (14). Alasan keputusan lama yang tak pernah tertulis tidak akan muncul; jangan dipaksa ditebak. Memory tumbuh dari kerja sehari-hari.
- Tanggal record mengikuti sumber, bukan waktu impor.
