# 15 — Roadmap dan milestone

> Status: v0.2, disetujui 2026-12-05 (D49). Urutan sengaja membuktikan **loop inti** (tangkap → ekstrak → simpan → suntikkan) pada satu pengguna dan satu agent dulu, sebelum membangun layanan, tim, impor, dan UI. Gerbang (13 §4) menentukan lanjut, ubah arah, atau berhenti.

## Ringkasan

| M | Nama | Hasil | Gerbang |
|---|------|-------|---------|
| M0 | Fondasi dan evaluasi | Dokumen desain, kerangka repo, harness replay, parser transkrip, baseline tanpa memory | **G0** |
| M1 | Loop inti (prototipe, lokal) | Claude Code: hook → spool → ekstraksi (1 provider) → SQLite → briefing di sesi berikutnya | **G1** |
| M2 | Keandalan dan keselamatan | Fail-open, spool/daemon, circuit breaker, pindai secret, incognito, hapus/ekspor, `doctor` | — |
| M3 | Retrieval dan siklus hidup | Hybrid retrieval, dedupe/merge, supersede, deteksi basi, konsolidasi, inbox review (CLI) | **G2** |
| M4 | Codex minimal + MCP (**tepat setelah G1**, paralel dengan M2–M3) | Adapter Codex minimal, tool MCP lengkap, evaluasi lintas agent | **GX** |
| — | Validasi pengguna luar (sebelum M5) | 3–5 developer luar memakai build lokal ≥ 2 minggu | **GU** |
| M5 | Layanan hosted | API, auth, Postgres(+vektor), RLS, token perangkat, sinkronisasi, worker ekstraksi | — |
| M6 | Tim | Workspace bersama, peran, atribusi, klaim tugas, kebijakan trust | **G3** |
| M7 | Proyek berjalan dan non-kode | Impor (git, dokumen, transkrip lama, unggahan), estimasi biaya/dry-run, workspace non-kode | — |
| M8 | Web UI | Inbox review, kelola/koreksi, ekspor, pengaturan, kesehatan memory | — |

## M0 — Fondasi dan evaluasi
**Status: selesai.** G0 tercatat di 13 §9. Rekrutmen GU dijadwalkan terpisah (D57). Pada penutupan M0, pemeriksaan fmt, clippy, dependensi, dan tes workspace Linux (termasuk bubblewrap) lulus. Dalam 50 pengukuran release dengan satu kueri FTS5 pada 1.000 record, start hook memiliki median 3,02 ms dan p95 4,02 ms (anggaran median < 20 ms).
- Dokumen ini disetujui; keputusan di 16 diperbarui.
- Kerangka repo sesuai 17 (kosong tapi bisa build dan tes).
- Parser transkrip Claude Code (adapter minimal, tes dengan fixture sintetis).
- Replay set awal (14 kasus berlabel, D56) dan harness untuk menjalankan memory-on/off. **Mulai dengan pilot 3–4 kasus** (satu kasus = transkrip + label + repo kecil/rubrik, 13 §1) untuk mengukur biaya penyusunan sebelum menskalakan.
- Pengukuran empiris Q16 (hook, `SessionStart`, `SessionEnd` Codex, FTS5 pada `rusqlite` bundled, start dan ukuran biner hook).
- Rekrutmen calon GU ditunda (D57).
- **Selesai bila:** harness berjalan, baseline tanpa memory tercatat (G0).

## M1 — Loop inti
- Hook `SessionStart`, `UserPromptSubmit` (sederhana), `Stop`/`SessionEnd` untuk Claude Code.
- Spool lokal + ekstraksi dengan satu provider (diselaraskan dengan 07) + penyimpanan SQLite.
- Briefing awal sesi dari record `active`.
- Pindai secret sederhana dan incognito dasar sejak awal (jangan ditunda).
- Eksperimen sebelum default dikunci (13 §4.2): ablation penyaringan keluaran tool, perbandingan tiga kandidat ekstraktor (menutup Q1), aturan asal bukti, penjaga gema.
- Penghapusan blok `<aimem-memory>` dan sesi tak terdaftar ditahan + peringatan aktif sudah ada di prototipe (04 §2, §7).
- Sinkron awal wajib dan status cache kosong (05 §6) berlaku juga di mode lokal bila ada lebih dari satu sumber.
- **Selesai bila:** G1 lulus pada replay set dan pada pemakaian nyata beberapa hari.
- **Jika G1 gagal:** jangan lanjut ke M5–M8. Evaluasi prompt ekstraksi, penyaringan transkrip, format briefing, atau model; pertimbangkan ulang arah.

## Batas waktu dan kriteria berhenti (M0–M1)
Gerbang kualitas saja membuat G1 bisa terus "hampir". M0 + M1 mencakup banyak hal (parser, harness eval, hook, spool, ekstraksi, SQLite, pindai secret, incognito), jadi dipecah menjadi irisan mingguan dengan hasil terukur agar kegagalan terlihat lebih awal.

**Angka di bawah disetujui pemilik produk sebagai batas sementara (16 D32) dan diukur ulang di pilot minggu 1.**

| Minggu | Irisan | Hasil terukur |
|--------|--------|---------------|
| 1 | Dokumen disetujui, **`AGENTS.md`/`CLAUDE.md` minimal (D48, sebelum irisan kode pertama)**, **Cargo workspace + CI (fmt, clippy, test)**, parser Claude + fixture sintetis, pengukuran Q16, pilot 3–4 kasus | Start biner hook terukur; 3–4 kasus berlabel dibekukan |
| 2 | Replay set 12–15 kasus dibekukan (dev + held-out), harness on/off, baseline tanpa memory | **G0**: baseline tercatat |
| 3 | Hook + spool + pindai secret + incognito + penyaringan 3 level; ekstraksi satu provider → SQLite | Pipeline berjalan ujung ke ujung pada 1 kasus |
| 4 | Briefing `SessionStart` + FTS per-prompt; putaran eval pertama | Angka pertama recall, noise, biaya per sesi |
| 5 | Eksperimen 13 §4.2 (ablation, 3 ekstraktor, aturan asal bukti), kalibrasi judge | Level penyaringan dan ekstraktor terpilih (dev set) |
| 6 | Konfirmasi di held-out, pemakaian nyata beberapa hari, keputusan G1 | **G1**: lulus / belum meyakinkan / gagal |

**Batas (D32, direvisi 2026-12-05):** N = **6 minggu** kerja sampai G1 dinilai; anggaran uang X = **US$100 total** untuk evaluasi dan API. X **tidak** mencakup langganan yang sudah ada maupun token agent pembuat kode (dilacak terpisah), dan **tidak** mencakup GX atau G2 (anggaran terpisah di M4/M3). Angka ini sementara sampai pilot minggu 1 mengukur biaya nyata per jalankan agent, per sesi ekstraksi, dan per panggilan judge.

**Pembagian X (usulan awal, disetel setelah pilot):**

| Pos | Isi | Batas |
|-----|-----|-------|
| Pilot minggu 1 | 3–4 kasus: ukur biaya nyata per run agent, per sesi ekstraksi, per panggilan judge | US$5 |
| Baseline G0 (sekali) | Memory-off, 12–15 kasus × 3 run. Tidak diulang antar putaran selama agent dan tugas sama | US$15 |
| Iterasi murah | Setel prompt ekstraktor lewat recall/noise/biaya, tanpa menjalankan agent | US$15 |
| Banding 3 ekstraktor | Di dev set; ByteDance hanya data sintetis (D15, D22) | US$10 |
| Kalibrasi judge | ≥ 3 kasus dinilai manual | US$5 |
| End-to-end dev | 1 putaran memory-on di dev set | US$12 |
| End-to-end held-out | 1–2 putaran memory-on untuk keputusan G1 | US$25 |
| Cadangan | Putaran ulang atau salah hitung | US$13 |

*Realisasi pilot (2026-12-05, 13 §7):* 17 run agent lewat langganan (16 disetujui + 1 uji awal), 6 panggilan ekstraksi `gpt-4o-mini` (~US$0,003 ditagih), judge lewat langganan Claude Code. **Terpakai dari X: ~US$0,003.** Biaya ekstraksi per sesi nyata diperkirakan US$0,005–0,018. Run Claude `sonnet` setara API US$0,05–0,09, jauh di bawah syarat US$0,35 di bawah ini.

**Syarat agar anggaran muat:** rata-rata biaya per jalankan agent ≲ US$0,35 (lantai: satu putaran penuh baseline + memory-on ≈ 90 run). Bila pilot menunjukkan > US$0,5: (i) jalankan agent eval lewat langganan (mode headless, memakai kuota; cek ketentuan layanan; `AIMEM_INTERNAL=1` mencegah loop hook), atau (ii) turunkan kasus ke 12, atau (iii) pakai model agent lebih kecil saat iterasi dengan konfirmasi akhir di agent sungguhan. **Aturan ≥ 3 run per kondisi (13 §4.1) tidak diturunkan.**

**Aturan berhenti:** bila di akhir minggu N G1 belum bisa dinilai, atau melewati N+2 minggu, atau **pemakaian anggaran mencapai 80% (US$80) tanpa vonis G1**, pemilik produk memilih **salah satu**: (a) **menyederhanakan cakupan M1** (mis. tanpa injeksi per-prompt, tanpa pindai canggih, satu provider) lalu dinilai ulang dengan batas baru yang ditulis, atau (b) **berhenti**. Tidak ada perpanjangan diam-diam. Pemicu di 80% (bukan 100%) agar pilihan (a) atau (b) masih punya dana untuk dijalankan. Checkpoint mingguan: bila irisan minggu tertentu meleset > 1 minggu, keputusan (a)/(b) diambil saat itu, bukan di akhir.

**Risiko sisa akibat anggaran US$100 (dicatat jujur):** proses dan aturan G1 tidak dipangkas (label dibekukan, ambang ditulis dulu, ≥ 3 run, judge lintas keluarga, kriteria biaya); yang menurun adalah **lebar dan margin bukti**:
- Held-out hanya dibuka 1–2 kali; tidak ada kesempatan kedua bila hasil ambigu.
- Hasil **"belum meyakinkan"** (13 §4.1 butir 4: perbesar ke ~30 kasus) tidak terjangkau oleh X. Putuskan **sebelum mulai** apa yang dilakukan bila itu terjadi: tambah dana kecil, atau tambah kasus lewat langganan, atau pilihan (a)/(b).
- Ablation (penyaringan tiga level, aturan asal bukti D20) dinilai lewat metrik murah (recall, noise, biaya), bukan dampak tugas end-to-end; bukti lebih lemah untuk mengunci default.
- Banding tiga ekstraktor di dev set kecil: selisih kecil bisa derau dan salah memilih pemenang.
- Iterasi dengan model agent lebih kecil dapat tidak persis mewakili agent sungguhan; konfirmasi akhir wajib di agent sungguhan.
- Judge mungkin tidak sekuat yang dianjurkan; bila kesepakatan dengan manusia < 0,8 (13 §4.1 butir 5), pengulangan memakan cadangan.
- Pemakaian nyata beberapa hari (gratis) adalah bukti pelengkap, bukan pengganti.

**Risiko jadwal karena Rust (D34):** kompilasi dan aturan ownership dapat memperlambat M0–M1. **Titik pemicu terukur (D35).** D34 **ditinjau** bila salah satu terjadi:
- **Akhir minggu 1:** (1) biner `aimem-hook` belum ada dengan **median start < 20 ms** (≥ 30 jalankan, dari spawn proses sampai exit, termasuk membuka SQLite dan satu kueri FTS5 pada cache ~1.000 record, **FTS5 aktif**); atau (2) Cargo workspace + CI (fmt, clippy, test) belum hijau; atau (3) irisan minggu 1 memakan > 1 minggu.
- **Akhir minggu 2:** harness eval on/off belum bisa menjalankan satu kasus ujung ke ujung.

Opsi saat ditinjau: lanjut dengan penyesuaian cakupan, atau pindahkan **hanya** harness eval dan ekstraktor ke bahasa yang lebih cepat diiterasi (kontrak netral bahasa membuatnya mungkin, 17 §1.2). Jangan menunggu minggu N untuk memutuskan.

## M2 — Keandalan dan keselamatan
Anggaran waktu hook, spool atomik, daemon + pemulihan, circuit breaker, cache baca, uji kekacauan (11 §7), pindai secret klien, penghapusan dan ekspor, `aimem doctor`. **Selesai bila** semua skenario kekacauan lulus.

## M3 — Retrieval dan siklus hidup
Embedding + BM25 + filter + boost (05), dedupe/merge dan supersede (04 §5), TTL dan stale (12), konsolidasi, inbox review di CLI, `aimem why`. **G2**: recall/presisi retrieval dan suntik-salah memenuhi target hasil kalibrasi.

## M4 — Codex minimal, MCP, dan gerbang lintas agent
**Dimajukan: dikerjakan tepat setelah G1**, bukan sesudah M3. M2 dan M3 dapat berjalan paralel dengannya, karena pembeda produk (lintas agent, 00 §5) harus diuji lebih awal.
- Adapter Codex minimal: hook `SessionStart`, `UserPromptSubmit`, `Stop`, `PreCompact`, `SessionEnd` (06 §4, terverifikasi di M0: 06 §5.1) memakai pembaca delta dan spool yang sama dengan Claude.
- Tool MCP lengkap (05 §5); evaluasi terpisah per agent.
- **GX (gerbang lintas agent):** catatan dari sesi Claude terpakai di sesi Codex dan sebaliknya pada replay set lintas agent. Dapat diuji **secara lokal** (dua agent berbagi satu store di device yang sama), tanpa menunggu layanan hosted. Lintas device baru teruji di M5.

## GU — Validasi pengguna luar (sebelum M5)
Biaya terbesar (layanan hosted, RLS, auth) baru dikeluarkan setelah nilai terbukti pada orang selain kita.
- **Siapa/berapa lama:** 3–5 developer luar, build **lokal** (satu device, Claude dan Codex), ≥ 2 minggu.
- **Kriteria calon:** memakai agent di **proyek nyata**; **minimal 2 dari 5 memakai kedua agent** (Claude Code dan Codex) agar pembeda lintas agent benar-benar teruji; proyeknya boleh mengirim transkrip ke penyedia LLM (kebijakan perusahaan/klien bisa melarang, jadi saring di awal).
- **Calon boleh non-developer** (mis. UI/UX designer, peneliti, penulis) **asalkan memakai Claude Code atau Codex secara rutin**; capture hanya bekerja untuk agent yang punya hook, bukan untuk chat web atau alat desain. Calon non-developer menguji workspace `non-code`/`mixed` (08 §3), yang belum teruji di tempat lain, jadi dianjurkan **melengkapi** calon developer, bukan menggantikannya. Karena hambatan pemasangan CLI lebih besar bagi non-developer, sediakan **pendampingan pemasangan** dan catat hambatannya sebagai temuan, bukan sebagai kegagalan peserta (D40).
- **Jadwal saat ini (D57):** rekrutmen ditunda dari M0 dan dapat dilanjutkan selama M1–M4. Uji pengguna dapat dimulai setelah prasyarat teknis di bawah terpenuhi. Jadwalkan paling sedikit dua minggu pemakaian sebelum M5.
- **Bentuk GU (D39):** *penuh* (3–5 orang) atau *ringan* (1–2 orang luar). GU ringan sah sebagai batas minimum, tetapi **bobot buktinya lebih lemah**: satu orang tidak mewakili pola pemakaian umum, dan pembeda lintas agent hanya teruji bila orang itu memakai kedua agent. Hasilnya dilaporkan sebagai **"bukti awal"**, bukan "terbukti". Pemakaian oleh pembuat sendiri **bukan GU** (itu dogfood, sudah termasuk di G1).
- **Target rekrutmen:** **≥ 5 calon yang berkomitmen**, ≥ 2 di antaranya memakai kedua agent. "Berkomitmen" = konfirmasi tertulis bahwa mereka akan memakai build ≥ 2 minggu di proyek nyata dan proyeknya boleh mengirim transkrip ke penyedia LLM.
- **Saat meninjau kesiapan GU:** bila yang berkomitmen **< 3**, pemilik produk memilih dan mencatatnya di 16: (a) **perluas rekrutmen** (M5 mundur), (b) **jalan terus tanpa GU**, atau (c) **GU ringan** dengan 1–2 calon yang sudah ada (D39). Opsi (b) menghapus perlindungan utama terhadap membangun layanan hosted yang tidak dipakai (D23), jadi harus dicatat sebagai **penerimaan risiko eksplisit**, dan G3 menjadi validasi eksternal pertama setelah biaya hosted dikeluarkan. Dengan 3–4 calon, GU tetap jalan dengan catatan bahwa bobot buktinya lebih lemah.
- **Prasyarat teknis:** M2 selesai (fail-open, pindai secret, incognito, hapus/ekspor, `doctor`) dan G2 lulus atau dikecualikan eksplisit; jangan memberikan build yang belum aman ke orang lain. Biner harus dapat dipasang tanpa runtime tambahan di OS calon (Q20).
- **Data mereka:** transkrip nyata pengguna luar dikirim ke penyedia LLM ekstraksi. Pakai **kunci API milik mereka sendiri** dan simpan lokal; tidak ada data ke kita; **bukan ByteDance** (D15); persetujuan eksplisit dan pengungkapan penyedia yang dipakai.
- **Kriteria:** angka tertulis di **13 §4.3**, ditetapkan sebelum calon pertama mulai dan tidak diubah sesudahnya. Umpan balik lewat wawancara/survei singkat; metrik otomatis hanya bila calon memilih ikut.
- **Hasil dan akibat (D41):** GU penuh lulus (≥ 3 calon) → M5 dan M6. **GU ringan (n < 3) yang lulus → "bukti awal": hanya M5 terbatas, tidak M6.** Gagal → ubah produk atau berhenti.

## M5 — Layanan hosted
**Prasyarat: G1, GX, dan GU lulus.** Lintas agent sudah terbukti lokal; M5 menambah lintas device. Bila GU hanya berlabel **bukti awal** (n < 3), yang dibuka adalah **M5 terbatas**: API, auth, sinkron perangkat, penyimpanan, worker ekstraksi, retensi, dan audit, **tanpa peluncuran luas dan tanpa fitur tim**. Perluasan menunggu bukti tambahan (13 §4.3).
API dan auth, penyimpanan produksi, RLS dan tes isolasi tenant (10 §2), token perangkat, sinkronisasi (09 §6), worker ekstraksi dengan antrean dan pagar biaya, retensi transkrip terjadwal, audit log. Mode lokal tetap ada untuk pengembangan.

## M6 — Tim
**Prasyarat:** GU penuh lulus, atau total ≥ 3 pengguna luar yang lulus kriteria 13 §4.3 (calon tambahan dapat direkrut selama M5). GU "bukti awal" saja **tidak cukup** (D41).
Anggota dan peran, scope `personal`/`workspace`, atribusi, klaim tugas, kebijakan trust owner, penandaan privat. **G3**: uji isolasi lulus, anggaran hook terpenuhi, satu atau dua tim nyata memakai ≥ 2 minggu dan melaporkan nilai kerja bersama (nilai individual sudah diuji di GU).

## M7 — Proyek berjalan dan non-kode
Pipeline impor (08 §5) dengan kursor inkremental dan estimasi biaya; sumber: git, dokumen, transkrip lama, unggahan; workspace `non-code`. **Selesai bila** impor proyek nyata menghasilkan kandidat yang dapat direview dengan biaya sesuai estimasi.

## M8 — Web UI
Inbox review, jelajah/cari/koreksi/hapus, riwayat supersede, ekspor, pengaturan retensi/provider/pengecualian, indikator kesehatan memory.

## Prinsip pengerjaan
- Satu irisan vertikal per PR, tes dulu (19).
- Tidak ada fitur tim, UI, atau impor sebelum G1 lulus.
- Setiap perubahan prompt ekstraksi/retrieval disertai hasil evaluasi (13 §3).
- Risiko yang dilacak: nilai produk (G1), format agent berubah, privasi/hukum, biaya LLM, posisi pasar (00 §5).
