# 16 — Keputusan dan pertanyaan terbuka

> Status: v0.2, disetujui 2026-12-05 (D49). Pakai default yang direkomendasikan kecuali manusia memutuskan lain, dan catat pilihan di PR.

## 1. Sudah diputuskan (dari diskusi 2026-12-04)

| ID | Keputusan | Catatan |
|----|-----------|---------|
| D1 | **Nama tetap aimem.** Ini proyek baru (v2) di branch `development`; kode dan dokumen v1 tetap di `main` | Branch dibuat dari `main` lalu semua file dihapus |
| D2 | Lingkup: proyek **kode dan non-kode** | Unit = workspace (08) |
| D3 | Pengguna: **solo dan tim** | Tim di M6, setelah G1 |
| D4 | Penangkapan **otomatis**; **bukan** file markdown di git sebagai sumber kebenaran | Jalur eksplisit tetap ada sebagai pelengkap |
| D5 | Produk berbentuk **layanan hosted** | Mode lokal hanya untuk prototipe/pengembangan |
| D6 | Agent awal: **Claude Code dan Codex** | MCP dan hook sama-sama dipakai |
| D7 | Penyedia LLM **dapat diganti**; model ByteDance diperbolehkan sebagai kandidat | Dipilih lewat evaluasi (07 §2) |
| D8 | Ekspor penuh dan terbuka wajib sejak awal | Anti vendor lock-in |
| D9 | Evaluasi ujung ke ujung adalah gerbang sebelum membangun tim/UI | 13 §4 |
| D10 | **Hook adalah jalur capture utama; daemon hanya jaring pengaman.** Idempotensi memakai hash isi per turn (rantai hash), bukan offset | Masukan hook terdokumentasi, format transkrip tidak (04 §1, 03 §6) |
| D11 | **Hook tidak menyentuh jaringan.** Injeksi hook membaca cache lokal (leksikal/FTS) yang diisi daemon; vektor hanya di server lewat MCP atau saat menyusun briefing | 05 §1, 11 §1 |
| D12 | Replay set dari sesi nyata beberapa proyek; label dibekukan **sebelum** kode ekstraktor ada; versi yang dikomit sintetis | 13 §1 |
| D13 | Aturan G1: ambang ditulis dulu, ≥ 3 run per kondisi, keuntungan harus konsisten, judge dikalibrasi manual | 13 §4.1 |
| D14 | Adapter Codex minimal **tepat setelah G1**; gerbang GX sebelum M5; M2–M3 paralel | 15 M4 |
| D15 | ByteDance hanya dievaluasi dengan data sintetis; bukan default untuk data nyata sampai tinjauan hukum selesai; hanya opt-in per workspace | 07 §2, 10 §7 |
| D16 | Record `personal` hanya untuk `preference`, netral proyek, evidence terkunci di workspace asal | 03 §2.4 |
| D17 | Kontrak 03 ditutup: `scope ∈ {workspace, personal, private}`, `session.visibility`, tabel `rejection`, skema `ingest_item` dan `audit_event` | 03 |
| D18 | **Sesi tak terdaftar ditahan lokal** (default 7 hari), tidak diunggah; peringatan aktif (`doctor`, `status`, baris status awal sesi, respons MCP); `aimem sessions adopt\|discard`; opsi unggah otomatis per workspace | 04 §7 (menjawab Q15 lama) |
| D19 | Blok `<aimem-memory>` dibuang dari turn di device (hook dan daemon, dengan tes kontrak); ekstraktor mengabaikan kutipan `ref rec_…`; **penjaga gema** untuk evidence dari turn yang menyusul suntikan | 04 §2, §5 |
| D20 | **`auto` hanya bila ada ≥ 1 evidence `origin=user`**; bukti hanya agent/tool → `unverified`. Dampaknya diukur di eval | 03 §2.3, 04 §3, 10 §4 |
| D21 | Penyaringan keluaran tool tiga level (`drop`/`errors`/`full`); default awal `errors` + path yang disentuh; ablation recall vs biaya di M1 sebelum dikunci | 04 §2, 13 §4.2 |
| D22 | Judge dari keluarga model berbeda, model terkuat terjangkau, tetap sama dalam satu putaran. Q1 ditutup lewat perbandingan tiga ekstraktor di dev set, dikonfirmasi di held-out; plus cek realisme privat | 13 §4.2 |
| D23 | Gerbang **GU**: 3–5 developer luar, build lokal, ≥ 2 minggu, sebelum M5. G3 tetap untuk validasi tim | 13 §4, 15 |
| D24 | **Sinkron awal wajib** saat `install`/`use`; sesi dengan cache kosong/usang tetap berjalan, status jelas, sinkron latar dipicu lewat sinyal lokal | 05 §6, 14 §2 |
| D25 | **Tulis lewat MCP dibatasi:** `remember` oleh agent selalu `unverified` + `origin=agent`; `correct` hanya mengusulkan (record `proposed` + `proposal`); `forget` hanya mengarsipkan record milik sesi itu sendiri atau mengusulkan; `verified` dan hapus sungguhan hanya manusia via CLI/web; kuota per sesi; semua diaudit | 04 §6, 03 §11, 10 §4 |
| D26 | Lingkungan tugas eval: kasus kode memakai repo kecil + commit dibekukan (sintetis, dikomit); kasus non-kode/tanpa tes memakai rubrik berbobot yang dibekukan bersama label; mulai dengan pilot 3–4 kasus | 13 §1 |
| D27 | G1 punya **kriteria biaya** (median per sesi dan per developer-bulan), ambang ditulis sebelum hasil. Gagal biaya memicu tuas 07 §4, tidak otomatis menggugurkan G1. Angka final: Q17 | 13 §4.1 |
| D28 | Keamanan cache lokal v1: izin file hanya pemilik, hapus otomatis saat token dicabut, usia maksimum cache offline, tanpa enkripsi sisi klien. **Risiko sisa** (perangkat dicabut saat offline) dicatat | 10 §10 |
| D29 | M0–M1 dipecah jadi irisan mingguan terukur dengan **batas waktu dan anggaran** serta aturan berhenti (sederhanakan cakupan atau berhenti). Angka batas: D32 | 15 |
| D30 | Rekrutmen calon GU **dimulai sekarang**, paralel dengan M0; minimal 2 dari 5 memakai kedua agent. **Calon belum ada: Q19 (kriteria: D33)** | 15 GU |
| D31 | **Ambang biaya G1 (ditetapkan 2026-12-04, sebelum ada hasil):** median biaya ekstraksi < US$0,05 per sesi; < US$5 per developer-bulan dengan asumsi 100 sesi/bulan | 13 §4.1 butir 7 |
| D32 | **Batas M0–M1 (disetujui sebagai batas sementara; direvisi 2026-12-05):** N = 6 minggu sampai G1 dinilai; anggaran evaluasi dan API X = **US$100 total** (sebelumnya ≈ US$150–1.000; diturunkan karena dana yang tersedia). X hanya mencakup eval dan API, **di luar** langganan yang sudah ada dan **di luar** token agent pembuat kode (dilacak terpisah). Pembagian per pos dan pemicu berhenti di 80% (US$80) ada di 15. Diukur ulang di pilot minggu 1; perubahan angka harus ditulis dan diputuskan pemilik produk. **GX dan G2 tidak tercakup X**; keduanya butuh anggaran terpisah | 15 |
| D33 | Kriteria calon GU disetujui: memakai agent di proyek nyata, minimal 2 dari 5 memakai kedua agent, proyek boleh mengirim transkrip ke penyedia LLM. **Nama calon belum diisi** | 15 GU |
| D34 | **Bahasa: Rust untuk seluruh proyek** (Jalur B, 2026-12-04): hook, daemon, CLI, MCP, server, eval. Kontrak tetap netral bahasa (JSON Schema, vektor uji JSON). Menggantikan usulan awal "TypeScript untuk prototipe". Peninjauan manusia atas Rust dibantu agent independen bila pemilik belum fasih (D35); risiko jadwal terhadap D32 dipantau lewat titik pemicu di 15 | 17 |
| D35 | **Titik pemicu tinjau ulang D34 dibuat terukur:** akhir minggu 1 → median start biner hook < 20 ms dengan FTS5 aktif, CI hijau, irisan selesai ≤ 1 minggu; akhir minggu 2 → harness eval menjalankan satu kasus ujung ke ujung. Peninjauan kode Rust dibantu **agent independen** bila pemilik belum fasih (default aman: anggap belum). Prompt/skema ekstraktor berupa file data berversi agar iterasi tidak butuh kompilasi ulang | 15, 17 §1.1 |
| D36 | **P7 (`user_quote`) ditolak.** Jalur resmi: ekstraksi dari turn pengguna, atau CLI/web oleh manusia; `aimem_remember` oleh agent tetap `unverified`. Naik ke `auto` lewat merge hanya bila badan ekuivalen | 04 §5–§6 |
| D37 | **Default non-blokir diterima (2026-12-04)**, masing-masing dengan milestone tinjau ulang di tabel Q (Q2, Q3, Q7, Q8, Q9, Q10, Q11, Q14, Q20). Q10 diputuskan **sebelum GU** karena menyentuh repo pengguna luar | 16 §3 |
| D38 | **Tenggat rekrutmen GU: akhir minggu 2** (≥ 5 calon berkomitmen, ≥ 2 memakai kedua agent). Terlewat → GU dijadwalkan ulang dan M5 mundur. Berkomitmen < 3 → keputusan (perluas rekrutmen / jalan tanpa GU sebagai penerimaan risiko eksplisit) diambil saat itu dan dicatat di sini | 15 GU |
| D39 | **GU ringan sah** (1–2 calon luar) sebagai batas minimum, dengan catatan bobot bukti lebih lemah dan hasil dilaporkan sebagai "bukti awal". Pemakaian pembuat sendiri bukan GU. **Calon #1 dan #2 sudah ada** (2026-12-04); nama tidak ditulis di repo sesuai aturan data pribadi (19) | 15 GU |
| D40 | **Calon GU boleh non-developer** (mis. UI/UX designer) bila memakai Claude Code/Codex secara rutin; dianjurkan melengkapi calon developer. Dengan pendampingan pemasangan, hambatan instalasi dicatat sebagai temuan. Replay set (13 §1) harus memuat kasus non-kode agar ekstraktor untuk non-kode teruji sebelum GU | 15 GU, 13 §1 |
| D41 | **Kriteria GU berupa angka, ditulis sebelum calon pertama mulai** (13 §4.3). GU ringan (n < 3) yang lulus berlabel **"bukti awal"** dan hanya membuka **M5 terbatas**; **M6 (tim) menunggu** total ≥ 3 pengguna luar yang lulus. GU ringan bukan mekanisme melewati gerbang | 13 §4.3, 15 |
| D42 | *(sebelumnya P1)* Transkrip mentah disimpan **tiga tingkat**: record dan evidence permanen, mentah sementara 14 hari. **Diterima 2026-12-04; tinjau ulang di M2** | 07 §5 |
| D43 | *(sebelumnya P2)* Mode lokal dan hosted dari **satu basis kode**. **Diterima 2026-12-04; tinjau ulang di spike M0:** apakah trait store dapat dibagi antara `rusqlite` (sinkron) dan `sqlx`/`tokio-postgres` (asinkron); jalur baca hook tetap sinkron dan terpisah dari trait asinkron | 02 §4, 17 |
| D44 | *(sebelumnya P3)* Tujuh tipe record awal: `decision`, `fact`, `attempt`, `incident`, `preference`, `handoff`, `overview`. **Diterima 2026-12-04; tinjau ulang di G1** (apakah tipe ada yang tak terpakai atau kurang) | 03 §2.1 |
| D45 | *(sebelumnya P4)* Hybrid retrieval (BM25 + embedding) dengan normalisasi skor. **Diterima 2026-12-04; tinjau ulang di G2/M3 lewat eval** | 05 §3, 18 |
| D46 | *(sebelumnya P5)* Briefing ~1500 token, per-prompt ~600 token dan hanya bila relevan. **Diterima 2026-12-04; tinjau ulang di G2/M3 lewat eval** | 05 §1 |
| D47 | *(sebelumnya P6)* Ekstraksi otomatis tidak langsung membuat `personal`; preferensi dibuat `workspace`/`private`, promosi ke `personal` oleh pengguna setelah validator netralitas. Berlaku di 03 §2.4 | 03 §2.4 |
| D48 | *(sebelumnya Q13)* `AGENTS.md`/`CLAUDE.md` versi minimal (satu halaman: menunjuk ke 19 dan merangkum invarian yang tak boleh dilanggar: 03 adalah kontrak, hook fail-open dan tanpa jaringan, fixture tanpa data nyata, rencana dulu, satu irisan per PR) dibuat **sebelum irisan kode pertama di minggu 1** dan diperbarui di akhir M0. **Diterima 2026-12-05; tinjau ulang di akhir M0** | 19 |
| D49 | **Dokumen desain v0.2 (00–19) disetujui pemilik produk** sebagai dasar M0, 2026-12-05. Perubahan berikutnya lewat PR dan dicatat di sini | 15 (M0) |
| D50 | **Kerangka workspace (M0 minggu 1):** dependensi antar-crate internal **ditambahkan saat pertama dipakai**, bukan dideklarasikan di stub (Rust 1.100 memperingatkan dependensi tak terpakai, dan `clippy -D warnings` menggagalkannya). Aturan 17 §3 ditegakkan CI lewat `scripts/check-deps.sh` (transitif, dependensi normal). Toolchain dipatok di `rust-toolchain.toml` (1.100.1, edition 2024) | 17 §3 |
| D51 | **Aturan `aimem-core` di CI (dari review PR #125):** core hanya boleh bergantung pada `aimem-schema`, `aimem-store`, `aimem-providers`, dan tidak boleh menarik (transitif) `rusqlite`, `sqlx`, `postgres`, klien HTTP, atau runtime async. Akibatnya implementasi konkret di `aimem-store`/`aimem-providers` harus di balik *feature* yang mati secara bawaan (atau dipisah ke crate sendiri) saat ditulis; pilih di PR pertama yang membutuhkannya. Diperiksa untuk semua target (`cargo tree --target all`) | 17 §3 |
| D52 | **Pemetaan transkrip Claude Code (M0 minggu 1, PR 2):** (a) blok `thinking` **dilewati** tapi dihitung (jumlah dan karakter): isinya draf hipotesis yang berisiko jadi noise, lebih panjang dari teks terlihat (di satu sesi contoh 21,5 rb vs 15,7 rb karakter), dan tidak tersedia setara di Codex (GX); (b) transkrip subagent (`subagents/`, `isSidechain`) **tidak dibaca**: prompt-nya dari agent, bukan pengguna (D20), isinya eksplorasi berisik, dan hasilnya sudah kembali lewat `tool_result`; (c) pemanggilan dan hasil tool jadi **dua event** dipasangkan lewat `call_id` agar pembacaan per delta tetap deterministik; (d) parser **tidak menyaring** isi (04 §2 di lapisan lain); (e) teks di baris `isMeta`/`isCompactSummary` ditulis Claude Code, bukan manusia, jadi **tidak pernah** menjadi event `user` (agar tidak lolos sebagai bukti pengguna, D20), dihitung, dan `tool_result`-nya tetap diambil; (f) kursor menyimpan status buang-baris-besar, identitas file, dan sidik jari 64 byte untuk mendeteksi penulisan ulang; reset menghasilkan event berulang yang dibuang dedupe `turn_key` (dari review PR #126). (a) dan (b) **diuji ulang di ablation M1** (13 §4.2): bila ada fakta penting yang hanya ada di sana, adapter dan 03 §12 diubah | 03 §12, 06 §3.1 |
| D53 | **Hook agent (M0 minggu 1, hasil Q16, 06 §5.1):** (a) installer menulis **`timeout` 2 detik** di setiap hook aimem, di kedua agent. Ini rem terakhir, bukan anggaran: anggaran tetap di 11 §2 dan ditegakkan hook sendiri; satuan field adalah detik bulat, dan 1 detik terlalu ketat bila disk dingin. Tanpa field ini hook yang macet menunda prompt pertama > 90 detik; (b) Codex memakai **`SessionEnd`** untuk flush akhir seperti Claude Code; daemon tetap jaring pengaman; (c) konteks disuntikkan lewat **JSON `hookSpecificOutput.additionalContext`**, bukan stdout biasa: keduanya berfungsi di kedua agent, tapi JSON terstruktur dan sama bentuknya; (d) harness eval memasang hook **per pemanggilan** (`claude --settings`, `codex exec -c hooks.*`) tanpa mengubah konfigurasi pengguna, menjalankan Codex dengan `--dangerously-bypass-hook-trust` (Codex melewati hook yang belum dipercaya tanpa pesan) dan stdin tertutup. Pemasangan untuk pengguna tetap lewat peninjauan `/hooks`, tidak memakai flag itu | 06 §5.1, 11 §2, Q4, Q16 |

## 2. Diputuskan sebagai usulan (menunggu konfirmasi)

| ID | Usulan | Alasan |
|----|--------|--------|
| P1–P6 | **Sudah dipindahkan ke §1 sebagai D42–D47** (P1→D42, P2→D43, P3→D44, P4→D45, P5→D46, P6→D47), diterima 2026-12-04 dengan milestone tinjau ulang masing-masing | Lihat §1 |
| ~~P7~~ | ~~`aimem_remember` oleh agent boleh menyertakan `user_quote`~~ | **Ditolak (D36, 2026-12-04):** substring tidak membuktikan dukungan pengguna atas isi `body`; D20 sudah menangkap kasusnya lewat ekstraksi (04 §6) |

## 3. Pertanyaan terbuka

| ID | Pertanyaan | Default yang direkomendasikan | Perlu diputuskan sebelum |
|----|-----------|-------------------------------|--------------------------|
| Q1 | LLM ekstraksi default? | **Cara menutup sudah diputuskan (D22):** bandingkan tiga kandidat (murah, menengah, ByteDance hanya sintetis) di dev set, konfirmasi di held-out. Pemenangnya belum ada | M1 |
| Q2 | Default retensi transkrip mentah? Apakah `0` untuk workspace sensitif? | 14 hari; 0 tersedia. **Diterima sebagai default 2026-12-04; tinjau ulang di M2** | M2 |
| Q3 | Database hosted? | Postgres + ekstensi vektor; SQLite untuk lokal. **Diterima sebagai default 2026-12-04; tinjau ulang di M5** (setelah verifikasi pgvector di M0) | M5 |
| Q4 | Kemampuan hook Codex? | **Terjawab (2026-12-05, D53):** Codex 0.172.0 punya `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Stop`, **`SessionEnd`** (terpicu di `codex exec`), dll.; `additionalContext` (dan stdout biasa) dari `SessionStart` dan `UserPromptSubmit` sampai ke model; hook yang belum dipercaya dilewati diam-diam. Hasil: 06 §5.1 | M0 |
| Q5 | Tech stack? | **Bahasa terjawab (D34: Rust).** Pilihan pustaka (MCP, Postgres, pgvector) diverifikasi di M0, lihat 17 §1 | M0 |
| Q6 | Model harga dan batas pemakaian? | Meter token ekstraksi per workspace; tentukan setelah ada data biaya | M5 |
| Q7 | Metode autentikasi? | Email + OAuth; SSO nanti. **Diterima sebagai default 2026-12-04; tinjau ulang di M5** | M5 |
| Q8 | Wilayah data dan penyedia yang boleh dipakai pelanggan? | Satu wilayah awal; daftar subprocessor publik. **Diterima sebagai default 2026-12-04; tinjau ulang di M5** (dan tinjauan hukum, 10 §8) | M5 |
| Q9 | Kebijakan saat akun dihapus: record workspace dianonimkan atau dihapus? | Dianonimkan atribusinya, isi tetap. **Diterima sebagai default 2026-12-04; tinjau ulang di M6** | M6 |
| Q10 | Apakah file penunjuk `.aimem.json` di-commit? | Opsional, dibiarkan ke pengguna. **Diterima sebagai default sementara 2026-12-04; wajib diputuskan sebelum GU** karena menyentuh repo pengguna luar | Sebelum GU |
| Q11 | Format unggahan dokumen untuk non-kode? | Teks/markdown/PDF dulu. **Diterima sebagai default 2026-12-04; tinjau ulang di M7** | M7 |
| Q12 | Apa yang dibawa dari v1 (kode vs hanya pelajaran)? | Lihat 18; mulai dari dokumen dan evaluasi, bukan kode. **Diterima sebagai default 2026-12-04; tinjau ulang di akhir M0** | M0 |
| Q13 | *(Sudah diputuskan: D48, 2026-12-05)* File aturan agent minimal dibuat di awal minggu 1, diperbarui di akhir M0 | Lihat D48 | M0 |
| Q14 | Bahasa dokumen dan kode? | Dokumen Bahasa Indonesia; identifier kode dan pesan CLI Inggris. **Diterima sebagai default 2026-12-04; tinjau ulang di akhir M0** | M0 |
| Q15 | Sesi yang tidak pernah didaftarkan hook: diunggah daemon atau ditahan? | **Terjawab (D18):** ditahan lokal 7 hari dengan peringatan aktif; opsi unggah otomatis per workspace | M2 |
| Q16 | Verifikasi empiris di M0: apakah `SessionStart` Claude Code memblokir dan berapa batas waktu bawaannya; apakah Codex punya `SessionEnd`; perilaku `additionalContext` pada `UserPromptSubmit` Codex; latensi hook nyata | Ukur dengan versi terpasang (Claude Code 2.1.335, Codex 0.172.0); set `timeout` eksplisit apa pun hasilnya. **Data awal (2026-12-04):** Node 26 start dingin ~40 ms (tidak lagi dipakai, D34). Kini ukur **start dan ukuran biner hook Rust**, verifikasi **FTS5 pada `rusqlite` bundled**, kematangan `rmcp`, dan crate pgvector (17 §1) **Hasil M0 minggu 1 (2026-12-05):** FTS5 aktif pada `rusqlite` 0.43.0 bundled (`libsqlite3-sys` 0.40.0, SQLite 3.54.1). Biner `aimem-hook` release 2,3 MiB (2.401.904 byte, Linux x86_64, LTO thin, strip). Start dari spawn sampai exit, termasuk membuka SQLite read-only dan satu kueri FTS5 berperingkat (`LIMIT 5`) pada cache sintetis 1.000 record: **median 2,6–3,5 ms, p95 3,4–5,0 ms** (4 putaran, 50–100 jalankan + 5 pemanasan, Linux 7.0, 4 CPU, cache OS hangat), diukur `tools/hook-bench`. **Kriteria start terpenuhi, jadi pemicu tinjau ulang D35 butir (1) tidak terpicu.** Hook membaca cache read-only dengan *busy timeout* 0: cache yang terkunci dilewati, tidak ditunggu. **Perilaku hook (2026-12-05, 06 §5.1, D53):** di kedua agent `SessionStart` memblokir prompt pertama sampai selesai; `timeout` bawaan > 90 detik (hook 90 detik tidak dibunuh); `timeout` eksplisit membunuh hook dan sesi lanjut; hook yang gagal tidak menghentikan sesi; konteks dari `SessionStart`/`UserPromptSubmit` sampai ke model. Di Claude Code `SessionStart` sejajar dengan startup (±3,5 detik di `-p`); di Codex tidak. Hanya mode headless yang diukur; TUI interaktif diperiksa saat dogfooding M1. **Q16 selesai** | M0 |
| Q17 | Ambang biaya G1 | **Terjawab (D31)** | — |
| Q18 | Angka N dan X untuk M0–M1 | **Terjawab (D32)** | — |
| Q19 | **Nama calon pengguna GU** (kriteria disetujui D33; **tenggat akhir minggu 2, D38**) | **Calon #1 dan #2 sudah ada (D39).** Sisanya masih dicari; target penuh 5 calon dengan ≥ 2 pemakai kedua agent, minimum GU ringan 1–2 calon. Hanya pemilik produk yang bisa mengisi | Akhir minggu 2 |
| Q20 | Pengemasan dan distribusi biner Rust untuk pengguna luar: OS yang didukung, cara pemasangan satu perintah, penandatanganan/checksum | Linux dan macOS dulu; Windows menyusul bila calon GU membutuhkannya. **Diterima sebagai default 2026-12-04; tinjau ulang saat persiapan GU** (setelah daftar calon diketahui, Q19) | Sebelum GU |

## 4. Risiko yang dilacak
| Risiko | Dokumen | Mitigasi singkat |
|--------|---------|------------------|
| Memory tidak membuat agent lebih baik | 13 | Gerbang G1 sebelum membangun lebih jauh |
| Hook memperlambat agent | 11 | Anggaran, fail-open, spool |
| Memory basi/bertentangan | 12 | TTL, stale, supersede, konsolidasi |
| Kebocoran/poisoning | 10 | Pindai, RLS, trust, label data, audit |
| Format/hook agent berubah | 06 | Adapter terisolasi, tes kontrak, `doctor` |
| Biaya LLM | 07 | Penyaringan, batch, pagar biaya |
| Vendor agent memperluas fitur memory | 00 §5 | Fokus lintas agent/tim/non-kode; uji nilai lebih awal |
| Hukum/kepatuhan | 10 §8 | Tinjauan ahli sebelum peluncuran hosted |
| Jadwal M0–M1 meleset karena Rust (pemilik tindakan: pemilik produk) | 15, 17 §1.1 | Pemicu tinjau ulang D34 yang terukur (start hook < 20 ms dengan FTS5, CI hijau, irisan ≤ 1 minggu di minggu 1; harness eval menjalankan satu kasus end-to-end di minggu 2); aturan berhenti di 15 (D34, D35) |
| Rekrutmen GU terlambat atau calon terlalu sedikit (pemilik tindakan: pemilik produk) | 13 §4.3, 15 | Tenggat akhir minggu 2 (D38); n < 3 berlabel "bukti awal" dan hanya membuka M5 terbatas (D41); Q19 (D38–D41) |
| Biaya ekstraksi di atas ambang (pemilik tindakan: pemilik produk) | 07, 13 §4.1 butir 7 | Gerbang G1 mensyaratkan median < US$0,05/sesi dan < US$5/dev-bulan pada 100 sesi (D31); tuas biaya di 07 |
| Gerbang GU ringan disalahgunakan jadi jalan pintas (pemilik tindakan: pemilik produk) | 13 §4.3, 15 | Kriteria angka ditulis sebelum calon pertama mulai dan tidak diubah sesudahnya; "bukti awal" tidak membuka M6 (D41) |

## 5. Cara menambah keputusan
Tambahkan baris di §1 dengan ID berikutnya, tanggal, dan alasan singkat; pindahkan dari §3 bila itu menjawab pertanyaan terbuka.
