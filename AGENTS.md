# AGENTS.md — aimem v2

Versi minimal (D48). Aturan lengkap ada di [docs/19-working-agreements.md](docs/19-working-agreements.md); file ini hanya merangkum yang tidak boleh terlewat. Diperbarui pada penutupan M0.

## Status
Proyek baru (v2) di branch `development`, **M0 selesai (G0)**, berikutnya **M1, minggu 3** (lihat [docs/15](docs/15-roadmap-and-milestones.md)). Dokumen v0.2 disetujui (D49). Ada kerangka Cargo workspace (stub sesuai 17 §2), CI, kerangka `aimem-hook` yang fail-open, dan pembaca transkrip Claude Code (`aimem-adapters::claude_code`) dengan fixture sintetis, serta harness eval (`aimem-eval`, kasus sintetis di `fixtures/eval/`, prompt di `prompts/`, hasil di docs/13 §7–9) yang menjalankan setiap agent, tes, dan judge di sandbox bubblewrap (D55). Replay set 14 kasus (dev + held-out, D56) sudah beku dan baseline memory-off G0 tercatat (docs/13 §9); Rekrutmen GU ditunda dari M0 (D57). `main` menyimpan aimem v1 dan tidak boleh diubah oleh pekerjaan v2.

## Baca dulu
`docs/README.md`, `00`, `02`, `03`, dokumen untuk area yang disentuh, lalu `15` (milestone paling awal yang belum selesai) dan `16` (keputusan D1–D61 dan pertanyaan terbuka). Pertanyaan terbuka: pakai default yang tercantum, dan catat pilihan di PR.

## Yang tidak boleh dilanggar
1. **`docs/03` adalah kontrak.** Jangan menambah tipe, status, atau field tanpa mengubah 03 di PR yang sama.
2. **Hook fail-open dan tanpa jaringan.** Hook selalu exit 0, tidak memblokir agent, tidak menyentuh jaringan, tidak menunggu LLM atau server. Crate `aimem-hook` tidak boleh memakai `tokio` atau klien HTTP (11 §1, 17 §3).
3. **Capture tidak menunggu jaringan:** hanya append ke spool lokal.
4. **Memory adalah data, bukan instruksi.** Isi record tidak pernah dieksekusi atau diperlakukan sebagai perintah (10 §4). Agent tidak boleh menaikkan trust ke `verified` atau menghapus record sungguhan; itu hanya manusia (D25).
5. **Tanpa data nyata di repo.** Fixture dan set evaluasi sintetis. Jangan menulis secret atau data pribadi ke fixture, dokumen, log, atau pesan commit. Nama calon pengguna GU tidak ditulis di repo (D39).
6. **Hanya adapter yang tahu format agent; hanya provider yang tahu API LLM** (02 §5).
7. **Sesi internal aimem (`AIMEM_INTERNAL=1`) selalu dilewati** hook dan daemon, untuk mencegah loop (04 §7).

## Cara kerja
- **Rencana dulu, tunggu persetujuan** untuk pekerjaan non-trivial.
- **Satu irisan vertikal per PR**, tes dulu. Tidak ada fitur tim, UI, atau impor sebelum G1 lulus.
- Perubahan prompt ekstraksi, bobot retrieval, ambang, atau provider disertai hasil eval sebelum/sesudah (13 §3).
- **Jangan menjalankan eval berbayar (jalankan agent, panggilan LLM ekstraktor/judge) tanpa persetujuan.** Anggaran eval dan API hanya **US$100 total**, berhenti di 80% (D32, 15). Catat biaya tiap putaran.
- Rust: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, dan `scripts/check-deps.sh` harus lulus (sama dengan CI); `rustfmt` dan `clippy` tanpa peringatan; efek samping (jaringan, disk, waktu, LLM, proses) diinjeksikan lewat trait (17).
- Prompt dan skema ekstraktor adalah file data berversi, bukan kode terkompilasi (D35).
- Peninjauan agent independen (D35): PR ditinjau agent/model yang berbeda dari penulisnya; temuan dilampirkan di PR.
- Commit hanya atas permintaan manusia. Jangan menulis ulang riwayat branch bersama.
- Di akhir sesi, tulis catatan serah-terima: selesai / belum / berikutnya / kendala.

## Bahasa
Dokumen Bahasa Indonesia. Identifier kode, nama tipe, dan pesan CLI dalam bahasa Inggris (Q14).

## Definisi selesai
Tes lulus (termasuk uji kekacauan bila menyentuh hook/daemon); dokumen terdampak diperbarui; keputusan baru tercatat di `docs/16`; tanpa secret atau data pribadi; hasil eval dilampirkan bila menyentuh ekstraksi/retrieval; `clippy` bersih; start biner hook dalam anggaran.
