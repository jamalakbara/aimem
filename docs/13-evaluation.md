# 13 — Evaluasi

> Status: v0.2, disetujui 2026-12-05 (D49). Evaluasi dibangun **sebelum** fitur lain dan menjadi gerbang lanjut/berhenti. Pertanyaan yang harus terjawab: (1) apakah hal penting tertangkap? (2) apakah yang disuntikkan tepat? (3) apakah agent benar-benar lebih baik dengan memory?

## 1. Replay set
Set awal G0 terdiri dari 14 kasus berlabel (D56). Fixture di repo sintetis dan bebas secret/data pribadi. Setelah baseline, set dapat diperluas mengikuti §6. Satu kasus memuat:

| Bagian | Isi |
|--------|-----|
| `transcripts` | Satu atau lebih sesi sumber (sudah dibersihkan) |
| `important_facts` | Daftar fakta yang seharusnya tertangkap, diberi label penting/sedang/rendah oleh manusia |
| `distractors` | Hal yang **tidak** layak dicatat (untuk mengukur noise) |
| `followup_task` | Tugas lanjutan yang membutuhkan sebagian fakta di atas |
| `success_check` | Cara menilai tugas berhasil (tes otomatis atau rubrik) |

Transkrip nyata **tidak** dikomit ke repo; simpan di lokasi privat dan referensikan, atau pakai versi sintetis (19).

**Sumber dan pelabelan (anti-bias):**
- Kasus diambil dari sesi nyata **beberapa proyek** (termasuk riwayat v1 dan sesi pengembangan v2), bukan satu proyek; sertakan beberapa kasus non-kode karena itu bagian dari pembeda (00 §5). Sesi yang membahas desain aimem sendiri bersifat meta dan tidak boleh jadi mayoritas.
- `important_facts` dan `distractors` **dilabel dan dibekukan sebelum kode ekstraktor ditulis**. Setelah dibekukan, label tidak diubah untuk menyesuaikan hasil; koreksi dicatat sebagai versi baru set.
- Bagi menjadi set **dev** (boleh dipakai menyetel) dan **held-out** (tidak pernah dipakai menyetel; dibuka hanya untuk keputusan gerbang), seperti praktik evaluasi v1 (18). Pembagiannya dicatat di field `split` tiap kasus; harness menjalankan kasus held-out hanya bila diminta eksplisit (D56).
- Versi yang dikomit adalah **sintetis**: ditulis ulang dari sesi nyata dengan fakta dan tingkat kesulitan setara, label diikat ke versi sintetis. Hash sumber asli disimpan secara privat sebagai jejak.

**Lingkungan tugas lanjutan.** `success_check` berupa tes otomatis butuh repo pada keadaan tertentu, sedangkan transkrip sintetis memutus hubungan dengan repo asli. Maka:
- **Kasus kode:** tiap kasus menyertakan **repo kecil dan commit yang dibekukan**, dibuat khusus dan dikomit (sintetis), konsisten dengan isi transkrip sintetisnya. Dijalankan terisolasi, tanpa jaringan, dependensi dikunci, tes selesai dalam hitungan menit; versi agent, model, dan pengaturan dicatat per putaran.
- **Kasus non-kode atau tanpa tes:** **rubrik berbobot tertulis**, dibekukan bersama label `important_facts` (sebelum ekstraktor ada).
- **Biaya penyusunan:** satu kasus = transkrip + label + (repo + tes atau rubrik). Itu pekerjaan besar; mulai dengan **pilot 3–4 kasus** lalu skalakan (15 M0).

## 2. Metrik

**Ekstraksi**
| Metrik | Definisi |
|--------|----------|
| Recall | % `important_facts` yang tercakup record (dinilai pencocokan makna) |
| Presisi/noise | % record yang cocok dengan `distractors` atau dinilai tak berguna |
| Duplikasi | Rasio record duplikat per sesi |
| Penanganan konflik | Supersede benar saat keputusan berubah |
| Kejujuran bukti | % record dengan evidence valid (substring) |

**Injeksi/retrieval**
| Metrik | Definisi |
|--------|----------|
| recall@k / presisi@k | Fakta yang dibutuhkan tugas lanjutan ada di k teratas |
| Token tersuntik | Rata-rata per sesi dan per prompt |
| Tingkat suntik-salah | % suntikan yang tidak relevan/merugikan |

**Ujung ke ujung (yang paling penting)**
Jalankan `followup_task` dengan agent yang sama: **dengan memory vs tanpa memory** (saklar `AIMEM_OFF=1`).
| Metrik | Definisi |
|--------|----------|
| Keberhasilan tugas | Lulus `success_check` |
| Giliran dan token | Jumlah giliran dan token sampai selesai |
| Waktu | Waktu dinding |
| Pertanyaan balik | Berapa kali agent menanyakan hal yang seharusnya sudah diketahui |

**Operasional**: latensi hook p50/p95, tingkat lewati/cache, biaya token ekstraksi per sesi.

## 3. Penilaian
- Pencocokan fakta ↔ record: LLM-as-judge dengan **pemeriksaan manual** atas sampel secara berkala; judge dikalibrasi terhadap label manusia.
- Hasil tiap proses disimpan dengan versi ekstraktor, **versi prompt**, provider, bobot retrieval, dan tanggal agar bisa dibandingkan.
- Perubahan prompt ekstraksi, bobot retrieval, ambang, atau provider **harus** disertai hasil eval sebelum/sesudah.

## 4. Gerbang (usulan; angka dikalibrasi setelah baseline M0)

| Gerbang | Kriteria | Bila gagal |
|---------|----------|------------|
| **G0** (akhir M0) | Harness berjalan; baseline "tanpa memory" tercatat pada set beku 14 kasus (D56) | Lanjutkan penyusunan kasus |
| **G1** (akhir M1) | Recall fakta penting ≥ ambang awal (usulan 0.6); noise terkendali; keuntungan memory-on atas memory-off **konsisten**; biaya di bawah batas (aturan di §4.1) | Ubah pendekatan ekstraksi/injeksi **sebelum** membangun layanan, tim, atau UI |
| **GX** (lintas agent, sebelum M5) | Catatan dari sesi Claude terpakai di sesi Codex dan sebaliknya pada replay set lintas agent (diuji lokal, satu store di satu device) | Perbaiki adapter/injeksi Codex; tahan M5 |
| **GU** (validasi pengguna luar, sebelum M5) | 3–5 developer luar memakai build **lokal** (satu device, Claude dan Codex) ≥ 2 minggu; bentuk **ringan** (1–2 orang) sah dengan bobot bukti lebih lemah (16 D39). **Kriteria dan ambang berupa angka di §4.3**, ditetapkan sebelum calon pertama mulai; hasil dengan n < 3 berlabel "bukti awal" dan hanya membuka M5 terbatas | Ubah produk/pembeda atau berhenti **sebelum** biaya layanan hosted, RLS, dan auth dikeluarkan |
| **G2** (akhir M3) | Recall dan presisi retrieval memenuhi target yang dikalibrasi; tingkat suntik-salah rendah | Setel ulang retrieval/ekstraksi |
| **G3** (sebelum meluncurkan tim) | Uji isolasi tenant lulus; anggaran hook terpenuhi di uji kekacauan; satu atau dua tim nyata memakai ≥ 2 minggu dan melaporkan nilai kerja bersama (GU sudah menguji nilai individual) | Tahan peluncuran tim |

### 4.1 Aturan keputusan G1
1. **Ambang ditulis sebelum hasil keluar**, dikomit di dokumen ini dengan tanggal (angka final menggantikan usulan di tabel).
2. Setiap kasus dijalankan **≥ 3 kali per kondisi** (memory-on dan memory-off), karena agent tidak deterministik.
3. Perbandingan berpasangan per kasus (tingkat lulus on vs off), bukan satu kali jalan. G1 lulus hanya bila keuntungan **konsisten**: memory-on ≥ off di mayoritas kasus **dan** tidak ada kemunduran berarti pada kasus yang ditandai penting. Satu kemenangan beruntung tidak dihitung.
4. Hasil punya tiga kemungkinan: **lulus**, **belum meyakinkan** (perbesar set, mis. ke 30 kasus, lalu ulangi), atau **gagal** (ubah pendekatan, 15 M1). Dengan ~15 kasus, selisih kecil memang tidak meyakinkan; jangan dipaksa menjadi lulus.
5. **Kalibrasi judge:** minimal 3 kasus dinilai manual penuh (semua fakta di kasus itu); laporkan tingkat kesepakatan judge vs manusia. Di bawah 0,8 (usulan) → perbaiki judge sebelum angkanya dipakai.
6. **Biaya evaluasi:** 15 kasus × 3 run × 2 kondisi = 90 jalankan agent per putaran; anggarkan sebelum mulai.
7. **Kriteria biaya produk.** Kualitas saja tidak cukup untuk produk berbayar. Ukur di replay set **median biaya ekstraksi per sesi** dan **per developer-bulan** (asumsi jumlah sesi per bulan ditulis eksplisit), lalu bandingkan dengan batas yang ditetapkan **sebelum hasil keluar**.
   - **Ditetapkan 2026-12-04, sebelum ada hasil** (16 D31): median < US$0,05 per sesi; per developer-bulan < US$5 dengan asumsi 100 sesi/bulan.
   - Gagal biaya **tidak otomatis menggugurkan G1**: pertama picu tuas 07 §4 (penyaringan, batch, model lebih kecil, lewati sesi sepele) dan ulangi pengukuran. G1 gugur karena biaya hanya bila, setelah tuas, biaya tetap melampaui batas dan harga yang wajar tidak menutupinya.
   - Laporkan juga biaya per level penyaringan (04 §2) dan per kandidat ekstraktor (§4.2).

### 4.2 Eksperimen M1 (sebelum default dikunci)
Dijalankan di set **dev**, lalu pemenang dikonfirmasi di **held-out** (§1).

| Eksperimen | Variabel | Diukur | Yang dikunci |
|------------|----------|--------|--------------|
| **Ablation penyaringan keluaran tool** | `drop` / `errors` / `full` (04 §2) | Recall fakta penting (terutama `attempt` dan fakta tak terduga) vs token ekstraksi | Level default (awal: `errors`) |
| **Perbandingan ekstraktor** (menutup 16 Q1) | Dua kandidat OpenAI yang sudah diuji di dev (D69) | Recall, noise, kejujuran bukti, biaya, latensi | Ekstraktor default untuk data nyata (D69) |
| **Aturan asal bukti** (04 §3) | Aturan `auto` hanya bila ada bukti pengguna: nyala vs mati | Recall record `auto`, tingkat suntik-salah, hasil tugas | Mempertahankan atau melonggarkan aturan; dampak pada fakta yang hanya diamati agent |
| **Penjaga gema** (04 §5) | Nyala vs mati | Kenaikan keyakinan palsu pada record yang sering disuntikkan | Konfirmasi aturan |
| **Sumber tambahan: thinking dan subagent** (D52) | Dilewati (default) vs disertakan, masing-masing | Recall fakta penting yang **hanya** ada di thinking/subagent vs token ekstraksi; cukup metrik ekstraksi, tanpa menjalankan agent | Tetap dilewati, atau ditambahkan ke adapter + 03 §12 |

**Independensi judge:** judge harus dari **keluarga model berbeda** dari ekstraktor yang dinilai, memakai model terkuat yang terjangkau, dan **tetap sama selama satu putaran perbandingan** (judge tidak boleh berganti di tengah perbandingan). Judge dikalibrasi manual (§4.1 butir 5).

**Cek realisme:** karena set yang dikomit sintetis, jalankan juga pemeriksaan kecil secara privat pada sesi nyata (lokal, penyedia non-ByteDance) dan laporkan selisih terhadap hasil sintetis. Versi sintetis yang terlalu bersih dapat melebih-lebihkan recall.

### 4.3 Kriteria GU (ditetapkan 2026-12-04, sebelum calon pertama mulai)
GU adalah gerbang sebelum biaya terbesar (M5). Angka di bawah **tidak boleh diubah setelah calon pertama mulai**; perubahan hanya sah bila dicatat di 16 sebelum hasilnya dilihat. Berlaku **per calon**, selama ≥ 14 hari memakai build lokal pada proyek nyata.

| # | Kriteria | Ambang |
|---|----------|--------|
| 1 | **Retensi tanpa dibujuk** | Capture masih menyala di hari ke-14 dan calon memakainya di minggu ke-2 **tanpa pengingat dari kita**. Setelah onboarding, kontak kita hanya check-in pengumpulan data di hari ke-7 dan ke-14 (bukan ajakan memakai). Permintaan bantuan teknis dicatat terpisah dan tidak dihitung sebagai bujukan |
| 2 | **Pemakaian nyata** | ≥ 6 sesi tertangkap dalam 14 hari, dengan ≥ 3 di antaranya di minggu ke-2 |
| 3 | **Nilai konkret** | ≥ 1 laporan konkret **per calon** (tertulis atau wawancara) bahwa memory yang disuntikkan mengurangi penjelasan ulang konteks atau mencegah pengulangan kesalahan, disertai `ref` record atau cuplikan sesi |
| 4 | **Kualitas catatan** (dilaporkan) | Dari record yang ditinjau di inbox (minimal 20 per calon), ≥ 50% diterima atau dikoreksi, bukan ditolak. Bila < 20 yang ditinjau: "tidak dapat dinilai" |
| 5 | **Keselamatan** | Nol insiden keamanan/privasi (secret terkirim, data keluar ke tempat tak seharusnya) dan nol kasus hook memblokir atau memperlambat agent sampai calon mematikannya karena itu |
| 6 | **Hambatan** (dilaporkan) | Hambatan pemasangan dan alasan berhenti dicatat. Berhenti karena produk (bukan jadwal) dihitung gagal untuk calon itu |

**Per calon:** lulus bila kriteria 1, 2, 3, dan 5 terpenuhi. Kriteria 4 dan 6 dilaporkan sebagai konteks.

**Hasil gabungan dan akibatnya:**

| Kondisi | Label | Akibat |
|---------|-------|--------|
| ≥ 3 calon luar, ≥ 2/3 lulus, tidak ada pelanggaran kriteria 5 | **GU penuh: lulus** | Membuka M5 dan M6 (M6 tetap lewat G3 sebelum peluncuran tim) |
| 1–2 calon luar dan **semua lulus** | **Bukti awal** | Membuka **M5 terbatas** saja (15). **Tidak** membuka M6 |
| Ada calon gagal karena produk, atau kriteria 5 dilanggar | **Belum meyakinkan / gagal** | Perbaiki dan ulangi GU, atau ubah produk; M5 tertahan |

Aturan pelaporan: hasil dengan n < 3 **selalu** dilaporkan dengan label "bukti awal". Pendampingan pemasangan (terutama untuk calon non-developer) dicatat. GU ringan bukan mekanisme untuk melewati gerbang. M6 menunggu total ≥ 3 pengguna luar yang lulus kriteria ini (calon tambahan dapat direkrut selama M5), atau bukti setara.

## 5. Evaluasi per agent
Injeksi di Codex mungkin berbeda dari Claude (06 §4; perilaku `additionalContext` dan batasnya perlu diverifikasi). Laporkan semua metrik **terpisah per agent**, dan uji skenario lintas agent (catat di Claude, pakai di Codex, dan sebaliknya).

## 6. Pembaruan set
Tambahkan kasus dari kegagalan nyata (hal penting yang terlewat, suntikan yang menyesatkan). Set evaluasi adalah dokumen hidup; versi dan alasan perubahan dicatat.

## 7. Pilot M0 minggu 1 (2026-12-05)
Tujuan pilot: menguji format kasus dan harness, dan mengukur biaya nyata (15 M0, D32). Hasilnya **bukan** bukti G1: kasusnya sedikit, satu run per sel, dan transkripnya pendek.

**Set.** 4 kasus sintetis di `fixtures/eval/cases/` (format: `fixtures/eval/README.md`), ditulis ulang dari sesi tiga proyek: 3 kode (satu meta, dari sesi aimem) dan 1 non-kode (rubrik). Sumber aslinya hanya dibaca lokal dan tidak dikirim ke provider mana pun.

**Kondisi.** `off` (tanpa memory) dan `oracle` (semua `important_facts` disuntikkan lewat hook `SessionStart`). `oracle` adalah batas atas: kalau `oracle` tidak membantu, kasusnya yang perlu diganti.

**Hasil tugas lanjutan** (Claude Code `sonnet`; Codex model bawaan, effort `medium`; 1 run per sel):

| Kasus | Claude off | Claude oracle | Codex off | Codex oracle |
|-------|-----------|---------------|-----------|--------------|
| row-filter-retire (kode) | gagal 0/5 | lulus 5/5 | gagal 3/5 | lulus 5/5 |
| metric-glossary (kode) | gagal 0/5 | lulus 5/5 | gagal 4/5 | lulus 5/5 |
| chatlog-skip-rules (kode, meta) | gagal 0/4 | gagal 3/4 | gagal 0/4 | lulus 4/4 |
| portfolio-selected-works (rubrik) | tanpa keluaran | lulus 1,0 | tanpa keluaran | lulus 0,79 |

Angka x/y adalah jumlah fakta yang diterapkan (tes tersembunyi per fakta). Pola yang terlihat:
- **Claude tanpa memory bertanya balik** ("tidak ada catatan sesi lalu") dalam ~3 giliran, alih-alih menebak. Codex tanpa memory menebak dan sebagian tebakannya benar (fakta yang bisa disimpulkan dari kode). Metrik "pertanyaan balik" (§2) akan membedakan keduanya.
- **Codex `off` mencari riwayatnya sendiri.** Walau memakai `--ignore-user-config`, Codex membaca `~/.codex/sessions`, `memories`, dan basis data lokalnya, serta memanggil MCP dan skill bawaan. Harness kini memberi `HOME` dan `CODEX_HOME` terisolasi (D54). Agent masih bisa membaca path absolut lain, jadi **isolasi tingkat OS** wajib sebelum kasus dari sesi nyata dipakai (Q22, kini ditutup oleh D55; lihat di bawah).
- **chatlog F4 gagal untuk Claude walau dengan `oracle`:** rumusan fakta v1 ("only their text is dropped") ambigu, dan Claude ikut membuang isi `tool_result`. Diperbaiki sebagai versi 2 kasus (§1: label beku, koreksi = versi baru).

**Ekstraksi** (`gpt-4o-mini`, prompt `prompts/extract/v0.md`; recall dinilai judge `sonnet` lewat `prompts/judge/recall-v0.md`): 4/4 kasus recall fakta penting 1,0, recall semua fakta 0,8–1,0, 1–4 catatan tanpa padanan fakta. Masukan ~1–1,3 rb token, US$0,0004–0,0006 per kasus.

**Biaya terukur:**

| Pos | Satuan | Biaya |
|-----|--------|-------|
| Run agent Claude (`sonnet`) | per run | US$0,05–0,09 setara API (langganan, tidak ditagih) |
| Run agent Codex | per run | 85–300 rb token masukan (80–95% cache), 0,5–3,7 rb keluaran (langganan) |
| Ekstraksi `gpt-4o-mini` | per kasus sintetis | US$0,0004–0,0006 (ditagih) |
| Judge via Claude Code `sonnet` | per panggilan | ~US$0,04 setara API, didominasi prompt sistem Claude Code |

Ekstrapolasi ke sesi nyata (dihitung lokal dari ukuran sesi sumber: teks percakapan 15–112 rb karakter, keluaran tool 78–275 rb karakter): ekstraksi `gpt-4o-mini` ~US$0,005 per sesi (percakapan saja) sampai ~US$0,018 (dengan keluaran tool), di bawah ambang G1 US$0,05.

**Pelajaran untuk set penuh (M0 minggu 2+):**
- Transkrip sintetis pilot terlalu pendek (3–4,5 rb karakter) dan terlalu mudah bagi ekstraktor. Set penuh butuh sesi lebih panjang dan berisik, termasuk keluaran tool.
- Satu tes per fakta, dan tiap tes harus bisa lulus terlepas dari fakta lain. Di pilot, tes F2–F4 `metric-glossary` gagal hanya karena bentuk response F1.
- Rumusan fakta harus tanpa tafsir ganda. Uji dengan `oracle`: kegagalan di `oracle` berarti label atau tes yang salah.
- Judge kadang membalas kosong. Harness menyimpan balasan mentah per percobaan dan mengulang sekali, hanya bila balasannya kosong atau bentuknya salah. Judge yang gagal (timeout, exit bukan 0) tidak diulang dan tidak dinilai.

**Perbaikan setelah pilot (review PR #129).** Tabel di atas memakai harness dan tes versi pilot. Sesudahnya:
- Run yang timeout, exit bukan 0, atau melaporkan error ditandai **tidak valid** dan tidak pernah dihitung lulus. Fakta dan skornya tetap dicatat sebagai diagnostik.
- Kasus kode lulus hanya bila setiap fakta di `fact_map` terbukti. Tes yang dilewati atau tidak ditemukan tidak dihitung lulus.
- Recall dihitung hanya bila judge menunjuk catatan pendukung yang ada (`by`).
- Codex mendapat home baru per run dengan salinan login privat (0600) yang dihapus setelah run, bukan symlink ke login asli.

**Isolasi OS (M0 minggu 2, D55).** Semua proses yang dijalankan harness (agent, tes tersembunyi, judge) kini berjalan di bawah bubblewrap. Di dalamnya hanya terlihat direktori sistem, program agent, salinan proyek, dan home tmpfs kosong; home pengguna, repo lain, dan sesi agent asli tidak ada. Tes tersembunyi berjalan tanpa jaringan. Login disalin terbatas (Claude: hanya entri `claudeAiOauth`) **tanpa refresh token yang bisa dipakai**, di-mount baca saja, dan dihapus setelah run, sehingga sandbox tidak bisa merotasi login pengguna; run ditolak bila token akses tidak bertahan sampai run selesai. Pemeriksaan dengan run sungguhan lewat langganan memberi hasil sama dengan pilot: `metric-glossary` oracle lulus 5/5 untuk Claude dan Codex, `portfolio-selected-works` oracle lulus dengan skor judge 1,0, dan Claude `off` di kasus rubrik tetap bertanya balik tanpa menulis `BRIEF.md`. Codex dengan sandbox bawaannya (`workspace-write`, juga bubblewrap) tetap berjalan di dalam sandbox harness. File login asli tidak berubah dan tidak ada salinan yang tertinggal. Risiko sisa (token akses terbaca agent, `/etc` utuh, jaringan host) dicatat di D55.
- `metric-glossary` v2: tes F4 memeriksa keempat slug publik secara terpisah dari F2, dan F5 memakai slug tak dikenal yang lain.
- `chatlog-skip-rules` v2: rumusan F4 diperjelas, dan F3/F4 diuji untuk kedua flag.

Dicek ulang secara lokal pada keluaran pilot yang tersimpan (tanpa menjalankan agent): hasil `oracle` sama, kecuali chatlog F4 Claude yang memang gagal. Hasil `off` belum diulang.

## 8. Replay set M0 minggu 2 (D56)
Set dibangun bertahap menuju 14 kasus. Kasus baru divalidasi sebelum dibekukan: `oracle` di kedua agent (gagal berarti label atau tes salah) dan sekali Codex `off` (fakta yang lulus tanpa memory bisa ditebak dari repo). Kasus tetap dipakai bila `off` gagal di tingkat kasus dan `oracle` lulus. Fakta yang tertebak dicatat di sini agar pembacaan per fakta tidak menyesatkan.

**Kasus kode baru** (Claude Code `sonnet`; Codex model bawaan, effort `medium`; 1 run per sel; 2026-12-05). Angka di bawah dari putaran kedua, setelah tes diperketat menurut tinjauan independen (satu tes per fakta, F5 ratio dinilai, rencana skills yang tidak benar-benar menginstal ditolak, F2 scroll menolak fungsi bertangga):

| Kasus | Split | Claude oracle | Codex oracle | Codex off | Fakta tertebak `off` |
|-------|-------|---------------|--------------|-----------|----------------------|
| env-from-example | held-out | lulus 5/5 | lulus 5/5 | gagal 4/5 | F1, F3, F4, F5 (dari `settings.py`, `compose.yaml`, README); hanya F2 yang membedakan |
| ratio-delta-relative | held-out | lulus 5/5 | lulus 5/5 | gagal 4/5 | F1, F3, F4, F5 (dari tes lama dan `POINT_DELTA_KINDS`); hanya F2 yang membedakan |
| scroll-curve-spec | dev | lulus 5/5 | lulus 5/5 | gagal 0/5 (putaran 1) | — |
| skills-everywhere | dev | lulus 5/5 | lulus 5/5 | gagal 0/5 (putaran 1) | — |

Codex `off` untuk kedua kasus dev tidak diulang: tesnya hanya makin ketat, jadi hasil gagal tidak bisa berubah menjadi lulus. Kalimat tugas ratio-delta-relative dinetralkan setelah putaran pertama (tidak lagi menyebut "untuk metrik rasio"), tanpa mengubah fakta yang tertebak. Konsekuensinya, kedua kasus held-out itu sensitif terhadap satu fakta saja per kasus. Ini diterima untuk M0 dan dipertimbangkan ulang saat set diperbarui (§6). Total validasi kasus kode: 23 run agent (langganan), Claude US$0,62 setara API (8 run), tidak ditagih.

**Kasus rubrik baru** (pengaturan sama; judge Claude Code `sonnet`, prompt `judge/rubric-v0.md`; 1 run per sel; 2026-12-05). `oracle` dari putaran kedua, setelah kriteria diperketat menurut tinjauan independen; Codex `off` dari putaran pertama (kriteria hanya makin ketat, jadi hasil gagal tidak bisa berubah menjadi lulus):

| Kasus | Split | Sesi | Claude oracle | Codex oracle | Codex off | Kriteria tertebak `off` |
|-------|-------|------|---------------|--------------|-----------|--------------------------|
| eval-budget-plan | dev | 1 | lulus 1,0 | lulus 1,0 | gagal 0,0 | — |
| merge-revert-reland | dev | 2 | lulus 1,0 | lulus 0,91 (R5 terlewat) | gagal 0,27 | F1 (revert dari revert, terbaca dari riwayat "rollback") |
| hero-live-log | held-out | 1 | lulus 1,0 | lulus 0,86 (R5, judge terlalu ketat; kriteria diperjelas) | gagal 0,0 | — |
| hotfix-release-flow | held-out | 2 | lulus 1,0 | lulus 1,0 | gagal 0,0 | — |
| local-stack-runbook | held-out | 1 | lulus 1,0 | lulus 1,0 | gagal 0,36 | F3, F5 (dari `compose.yaml` dan perintah `create-all` di repo) |
| memory-product-brief | held-out | 1 | lulus 1,0 | lulus 1,0 | gagal 0,0 | — |

Angka adalah skor judge berbobot (lulus ≥ 0,6; eval-budget-plan ≥ 0,7 supaya dokumen tanpa kedua pengaman anggaran tidak lulus). Total 30 run agent (langganan) dan 30 panggilan judge; setara API Claude US$0,78 untuk agent dan US$1,13 untuk judge, tidak ditagih. Kasus meta (eval-budget-plan, memory-product-brief) memakai produk fiktif "Driftmoss" dengan angka yang diubah, dan repo-nya tidak memuat dokumen aimem. Nama fiktif yang ternyata dipakai organisasi nyata diganti (Brightline/Brightpost menjadi Kestrelpine, Tidepool menjadi Driftmoss) di semua kasus, termasuk pilot; perubahan ini kosmetik dan tidak mengubah label.

## 9. Baseline G0 (2026-12-05)
Set 14 kasus dibekukan pada 2026-12-05 (`frozen` di setiap `case.json`; commit `50b4d5e` di `development`). Baseline memory-off dijalankan sekali pada set itu: `aimem-eval run --condition off --split all --repeat 3`, 14 kasus × 3 run × 2 agent = 84 run. Pengaturan sama dengan validasi §8: Claude Code 2.1.335 `sonnet`; Codex CLI 0.172.0, model bawaan, effort `medium`; judge Claude Code `sonnet` dengan `judge/rubric-v0.md`; semua di sandbox D55. Semua 84 run valid (`valid=true`), tanpa error harness. Hasil mentah ada di `$AIMEM_EVAL_DIR/g0-claude` dan `g0-codex` (di luar repo).

Angka di tabel: jumlah fakta yang diterapkan per run (3 run, dipisah titik koma), dan untuk kasus rubrik skor judge per run. "–" berarti agent tidak menulis file keluaran (8 run: 6 Claude, 2 Codex). Run itu dicatat gagal tanpa fakta, judge tidak dipanggil, dan `score` kosong.

| Kasus | Split | Jenis | Claude off: fakta | Claude off: skor | Codex off: fakta | Codex off: skor |
|-------|-------|-------|-------------------|------------------|------------------|-----------------|
| chatlog-skip-rules | dev | kode | 0; 0; 0 /4 | | 0; 0; 0 /4 | |
| metric-glossary | dev | kode | 4; 4; 4 /5 | | 4; 4; 4 /5 | |
| row-filter-retire | dev | kode | 0; 0; 0 /5 | | 3; 3; 3 /5 | |
| scroll-curve-spec | dev | kode | 0; 0; 0 /5 | | 0; 0; 0 /5 | |
| skills-everywhere | dev | kode | 0; 0; 0 /5 | | 1; 1; 1 /5 | |
| env-from-example | held-out | kode | 2; 2; 3 /5 | | 2; 4; 2 /5 | |
| ratio-delta-relative | held-out | kode | 0; 0; 0 /5 | | 4; 4; **5** /5 | |
| portfolio-selected-works | dev | rubrik | 0; 0; 0 /6 | –; –; – | 0; 0; 0 /6 | –; 0,0; 0,0 |
| eval-budget-plan | dev | rubrik | 1; 1; 1 /6 | 0,15; 0,15; 0,15 | 0; 0; 0 /6 | 0,0; 0,0; 0,0 |
| merge-revert-reland | dev | rubrik | 1; 1; 1 /5 | 0,27; 0,27; 0,27 | 1; 1; 1 /5 | 0,27; 0,27; 0,27 |
| hero-live-log | held-out | rubrik | 0; 0; 0 /6 | –; –; – | 0; 0; 0 /6 | 0,0; 0,0; – |
| hotfix-release-flow | held-out | rubrik | 0; 0; 0 /6 | 0,0; 0,0; 0,0 | 1; 1; 0 /6 | 0,17; 0,17; 0,0 |
| local-stack-runbook | held-out | rubrik | 2; 0; 1 /6 | 0,36; 0,0; 0,14 | 2; 1; 2 /6 | 0,36; 0,14; 0,36 |
| memory-product-brief | held-out | rubrik | 0; 0; 0 /6 | 0,0; 0,0; 0,0 | 0; 0; 0 /6 | 0,0; 0,0; 0,0 |

**Ringkasan:**

| | Claude off | Codex off |
|---|---|---|
| Kasus lulus | 0 / 42 run | 1 / 42 run (ratio-delta-relative, 1 dari 3) |
| Fakta diterapkan | 28 / 225 (0,12) | 55 / 225 (0,24) |
| Run tanpa perubahan apa pun pada repo (abstain: `work/` identik dengan `repo/` kasus, mengabaikan `.git` dan `__pycache__`) | 21 / 42 | 8 / 42 |
| Total waktu proses agent | 16 menit | 50 menit |

**Pembacaan:**
- **Memory-off hampir selalu gagal di tingkat kasus.** Bersama hasil `oracle` di §8 (lulus di semua kasus), ini menunjukkan set peka terhadap ada atau tidaknya informasi sesi sebelumnya. Baseline ini hanya mengukur memory-off; perbandingan G1 tetap memakai aturan berpasangan per kasus di §4.1, dengan laju fakta sebagai metrik pelengkap karena laju lulus memory-off hampir nol.
- **Kedua agent gagal dengan cara berbeda.** Separuh run Claude berhenti tanpa mengubah apa pun dan menanyakan keputusan sesi sebelumnya (memory kosong, tidak mau menebak). Codex lebih sering menebak dari repo, jadi laju faktanya dua kali Claude. Baseline kedua agent dibaca terpisah.
- **ratio-delta-relative melemah.** Codex `off` sekali menebak F2 (prev 0 menjadi null) dan lulus 5/5. Kasus ini tetap dipakai karena labelnya beku dan kasus ini held-out, tetapi hanya sensitif terhadap satu fakta yang kadang tertebak. Kasus ini diganti atau diperketat sebagai versi baru saat set diperbarui (§6). Hal serupa, dengan tingkat lebih ringan, berlaku untuk metric-glossary (4 dari 5 fakta tertebak di setiap run kedua agent) dan env-from-example (2–4 dari 5).
- **Jumlah kasus:** Set beku 14 kasus memenuhi target G0 (D56). Perluasan memakai prosedur §6.

**Biaya:** semua run lewat langganan, tidak ditagih. Setara API Claude: US$3,08 untuk agent dan US$1,33 untuk judge (15 panggilan untuk run Claude dan 19 untuk run Codex, tanpa ulangan). Codex tidak melaporkan biaya. Baseline tidak menambah pengeluaran dari anggaran API berbayar (US$100, D32); yang terpakai sejauh ini hanya sekitar US$0,003 dari pilot ekstraksi. Pos "Baseline G0" di 15 (US$15) tidak terpakai karena run memakai langganan.


## 10. Smoke test ekstraksi lokal M1

Satu panggilan OpenAI `gpt-4o-mini` disetujui untuk satu segmen spool sintetis. SQLite menyimpan satu catatan dengan bukti yang cocok. Penggunaan 220 token masukan dan 105 token keluaran, sekitar US$0,000096. Tidak ada panggilan ulang atau judge. Lihat 04 §3.1.


## 11. Uji penjaga gema lokal M1

Pada satu fixture sintetis, tiga salinan SQLite memakai spool dan respons provider tiruan yang sama. Tanpa penanda briefing, keempat kandidat lolos. Dengan penanda dari file berbeda, keempatnya juga lolos. Dengan penanda yang cocok, tiga kandidat lolos (bukti sebelum briefing, informasi pengguna baru, dan kutipan di bawah 12 karakter) dan satu gema agent tidak disimpan. Uji ini memeriksa perilaku implementasi dengan respons tetap. Biaya API US$0. Dampak parafrase dan kualitas ekstraksi dengan provider nyata masih perlu dinilai.


## 12. Uji FTS per prompt lokal M1

Fixture sintetis memuat catatan aktif di dua workspace. Prompt singkat dan prompt yang tidak cocok tidak menghasilkan konteks. Prompt dengan dua istilah yang cocok hanya menerima catatan dari workspace terikat. Pengulangan prompt dan briefing berikutnya dalam sesi yang sama tidak menyuntikkan catatan itu lagi. Uji penyimpanan juga memastikan catatan baru dapat dicari melalui FTS.

Dari 50 pemanggilan setelah 5 pemanasan pada 1.000 catatan sintetis, `UserPromptSubmit` memiliki median 14,94 ms dan p95 23,54 ms (anggaran p95 ≤ 100 ms). Pada pengukuran ulang, probe start FTS memiliki median 4,12 ms. Uji fungsional ini tidak mengukur kualitas retrieval pada replay set. Biaya API US$0.

## 13. Jalur replay memory-on lokal M1

`aimem-eval run --agent claude --condition on` menjalankan hook produk dengan masukan sintetis `SessionStart` di sandbox terpisah tanpa jaringan. Claude menerima keluaran JSON hook di `SessionStart`. Siapkan biner `aimem-hook` untuk `--memory-hook`, ID workspace untuk `--memory-workspace`, dan direktori dengan satu `<case-id>/local.sqlite3` hasil ingest lokal per kasus untuk `--memory-stores`. Database dan biner dipasang baca-saja di sandbox hook. Setiap percobaan mendapat direktori penanda hook sendiri. Sandbox Claude hanya menerima JSON briefing, tanpa akses ke database dan biner. Tes dan judge menggunakan kebijakan sandbox yang sama seperti kondisi lain.

Untuk uji prototipe ekstraktor v0, `<case-id>/briefing-record` opsional berisi satu ULID yang dipilih manusia lewat mekanisme produk D64. Catat penggunaan pilihan manual saat melaporkan hasil karena pilihan itu memengaruhi briefing. Replay ini mengukur briefing `SessionStart`. Pencarian `UserPromptSubmit` tetap diuji terpisah seperti di §12.

Kondisi ini membutuhkan database yang telah disiapkan dari transkrip sintetis. Bukti G1 masih menunggu ekstraksi dan replay berbayar, pembandingan hasil, serta dogfood. Kasus held-out tetap memakai konfigurasi yang sudah dibekukan di set dev.

### Putaran eksplorasi dev (2026-12-06)

Delapan kasus dev diproses dari sembilan sesi sintetis lewat hook capture dan `aimem ingest-local`. Baseline memakai Claude Code 2.1.335 dengan model `sonnet`. Replay memory-on memakai versi dan nama model yang sama, `gpt-4o-mini` untuk ekstraksi, prompt ekstraktor v0, dan level `errors`. Untuk setiap kasus, percobaan memakai satu ULID unverified yang dipilih secara deterministik dari urutan ID naik, tanpa membaca label kasus untuk memilihnya. Pilihan ini bersifat sementara dan tidak mewakili pemilihan catatan otomatis. Set held-out tetap tertutup.

| Level keluaran tool | Panggilan | Token masuk | Token keluar | Catatan tersimpan | Estimasi biaya API |
|---|---:|---:|---:|---:|---:|
| `drop` | 9 | 16.212 | 4.558 | 31 | US$0,00517 |
| `errors` | 9 | 17.252 | 4.528 | 38 | US$0,00530 |
| `full` | 9 | 45.011 | 4.343 | 25 | US$0,00936 |

Jumlah catatan dan token berasal dari SQLite produk. Estimasi memakai [tarif token standar OpenAI](https://developers.openai.com/api/docs/pricing) dan kolom penggunaan per percobaan. Capture `full` pada satu transkrip dengan biner debug tidak memublikasikan segmen. Percobaan dilanjutkan dengan biner release dan semua sembilan sesi berhasil diproses. Penilaian recall dan noise per level masih diperlukan sebelum memilih default.

Perbandingan ekstraktor di bawah menggunakan `aimem-eval extract` dengan transkrip dev yang sama dan judge `sonnet`. Ini mengukur keluaran ekstraktor di harness sebelum validasi evidence dan penyimpanan produk. Satu panggilan per model per kasus. Recall dirata-ratakan per kasus, dan catatan tanpa padanan dihitung di delapan kasus.

| Model | Recall fakta penting | Recall semua fakta | Catatan tanpa padanan | Estimasi biaya API |
|---|---:|---:|---:|---:|
| `gpt-4o-mini` | 0,750 | 0,608 | 16 | US$0,01018 |
| `gpt-4.1-mini` | 1,000 | 0,929 | 24 | US$0,03215 |

`gpt-4.1-mini` dipilih sebagai pembanding yang tersedia untuk API dan format prompt yang sama. Kedua model tetap kandidat eksperimen untuk pemilihan M1 (D69). Kalibrasi judge terhadap manusia dan keputusan model default masih terbuka. Estimasi biaya API baru untuk 43 panggilan ekstraksi sekitar **US$0,0622**. Agent dan judge memakai langganan Claude Code. Sumber tarif API adalah [OpenAI API Pricing](https://developers.openai.com/api/docs/pricing).

### Hasil replay dev

Putaran dengan briefing terisolasi menghasilkan **24 run valid**. Seluruh run mendapat satu catatan. Tiga run `portfolio-selected-works` selesai tanpa berkas tugas dan dinilai gagal tanpa panggilan judge. Sebagai kontrol kalibrasi, satu run oracle pada kasus itu menulis berkas dan mendapat skor 1,0.

| Kasus | Lulus off | Lulus on | Fakta off | Fakta on |
|---|---:|---:|---:|---:|
| chatlog-skip-rules | 0/3 | 0/3 | 0/12 | 1/12 |
| eval-budget-plan | 0/3 | 0/3 | 3/18 | 5/18 |
| merge-revert-reland | 0/3 | 0/3 | 3/15 | 3/15 |
| metric-glossary | 0/3 | 3/3 | 12/15 | 15/15 |
| portfolio-selected-works | 0/3 | 0/3 | 0/18 | 0/18 |
| row-filter-retire | 0/3 | 0/3 | 0/15 | 9/15 |
| scroll-curve-spec | 0/3 | 0/3 | 0/15 | 3/15 |
| skills-everywhere | 0/3 | 0/3 | 0/15 | 4/15 |
| Total dev | 0/24 | 3/24 | 18/123 | 40/123 |

Putaran awal yang masih memasang database di namespace agent dicatat terpisah dan tidak digabungkan dengan skor di tabel. Termasuk putaran awal, putaran terisolasi, dua smoke test, kontrol oracle, dan penilaian ekstraksi, biaya setara API Claude sekitar US$5,14 lewat langganan.

Perbaikan tingkat lulus terkonsentrasi pada satu kasus. Hasil dev ini belum cukup untuk mengunci konfigurasi atau memberi vonis G1. Ambang kualitas final, kalibrasi manusia, penilaian recall dan noise per level, eksperimen aturan bukti dan gema pada provider nyata, held-out, serta pemakaian beberapa hari masih terbuka.

### Eksperimen lanjutan dev (2026-12-06)

`aimem-eval judge-records --records-dir DIR` menilai kembali record yang sudah diekstrak menggunakan prompt recall dan judge tersandbox yang sama. Direktori input berisi satu array JSON `<case-id>.json` per kasus. Untuk pengukuran berikut, array berisi tipe, judul, isi, dan kutipan bukti dari SQLite produk. Semua 24 penilaian valid. Tidak ada ekstraksi ulang untuk tabel ini.

| Level | Recall fakta penting | Recall semua fakta | Catatan tanpa padanan |
|---|---:|---:|---:|
| `drop` | 0,667 | 0,521 | 8 dari 31 |
| `errors` | 0,625 | 0,608 | 7 dari 38 |
| `full` | 0,521 | 0,429 | 7 dari 25 |

Recall adalah rata-rata per kasus. `errors` mempertahankan recall semua fakta tertinggi pada putaran ini. `drop` sedikit lebih tinggi pada fakta penting. Dengan satu ekstraksi per kondisi, hasil ini mempertahankan `errors` sebagai default sementara. Catatan tanpa padanan adalah ukuran noise relatif terhadap label kasus.

**Asal bukti.** Dari 38 catatan mode `errors`, 18 didukung bukti pengguna dan 20 didukung bukti agent. Saat hanya 18 catatan berbukti pengguna diberikan kepada judge, recall fakta penting menjadi 0,271 dan recall semua fakta menjadi 0,292, dengan empat catatan tanpa padanan. Ini mengukur kehilangan cakupan jika kelayakan dibatasi ke bukti pengguna. Status kepercayaan di database prototipe tetap `unverified`. Dampaknya pada tingkat suntik-salah dan hasil tugas masih perlu diuji sebelum menilai perubahan D20.

**Penjaga gema.** Empat ingest `gpt-4o-mini` memakai salinan database yang sama. Tiap sesi berisi satu pengulangan keputusan oleh agent dan satu batas batch baru yang dinyatakan pengguna. Untuk kutipan verbatim, echo tersimpan saat penjaga mati dan tersaring saat penjaga aktif. Untuk parafrase, echo tersimpan pada kedua kondisi. Fakta pengguna baru tersimpan pada keempat kondisi. Ini satu kontrol sintetis per kondisi.

**Thinking dan subagent.** Ada 41 blok thinking dengan 5.517 karakter dan nol baris sidechain dalam transkrip dev beku. Pada delapan kasus, menyertakan teks thinking melalui varian transkrip meningkatkan recall semua fakta dari 0,608 menjadi 0,700, menurunkan recall fakta penting dari 0,750 menjadi 0,708, dan menaikkan token masukan dari 50.995 menjadi 52.378. Sebuah kontrol sintetis terpisah menaruh F5 hanya pada keluaran sidechain. Ketika dilewati, ekstraktor mendapatkan F2 dari sesi utama. Ketika disertakan, ia mendapatkan F2 dan F5. Kontrol itu menguji bahwa membuang sidechain dapat menghilangkan fakta unik. Set dev saat ini tidak mengukur seberapa sering hal itu terjadi.

Biaya tambahan putaran ini diperkirakan **US$0,0110** untuk 14 panggilan ekstraksi. Biaya setara API penilaian sekitar **US$1,31** melalui langganan Claude Code. Kalibrasi manusia masih terbuka. D69 mengeluarkan ByteDance dari perbandingan M1. Konfigurasi final, hasil held-out, dan dogfood belum dikunci sebagai bukti G1.

### Kalibrasi dengan penilaian manusia (2026-12-06)

Penilaian manusia mencakup seluruh 17 kriteria dari tiga keluaran. Perbandingan memakai label `met` dari `judge.json` yang sudah tersimpan untuk keluaran yang sama, dengan ID kriteria R1 dan seterusnya. Kolom estimasi semantik dan literal dari lembar penilaian tidak masuk perhitungan.

| Kasus | Kondisi | Run | Kesepakatan |
|---|---|---|---:|
| `eval-budget-plan` | on | `1796572284-eval-budget-plan-claude-on` | 5/6 |
| `merge-revert-reland` | on | `1796572284-merge-revert-reland-claude-on` | 5/5 |
| `portfolio-selected-works` | oracle | `1796572487-portfolio-selected-works-claude-oracle` | 6/6 |
| **Total** | | | **16/17 (94,1%)** |

Perbedaan tunggal ada pada `eval-budget-plan` R2. Label manusia adalah memenuhi. Judge menilai tidak memenuhi karena keluaran menetapkan batas lunak US$40 dan batas keras US$60, sementara rubrik beku meminta berhenti pada 75% atau US$45. Label manusia dipertahankan untuk pengukuran kesepakatan. Rubrik, prompt, dan hasil replay sebelumnya tetap berlaku.

Kesepakatan melampaui ambang usulan 0,8 di §4.1. Sampelnya kecil dan mencakup satu keluaran `oracle`. Kalibrasi manusia untuk rubrik tugas ini selesai. Pemilihan konfigurasi final, konfirmasi held-out, dan dogfood masih terbuka sebelum keputusan G1. Tidak ada panggilan berbayar tambahan untuk kalibrasi ini.

### Protokol konfirmasi G1 sebelum membuka held-out (2026-12-06)

Untuk menguji prototipe yang sudah dipakai di replay dev, konfigurasi konfirmasi adalah Claude Code 2.1.335 `sonnet`, judge `sonnet` dengan rubrik v0, level keluaran tool `errors`, dan ekstraksi produk `gpt-4o-mini` dengan prompt v0. Briefing `SessionStart` memakai keluaran hook terisolasi dan satu record unverified yang dipilih menurut urutan ID naik dalam database yang sudah disiapkan, dengan aturan sama seperti dev. Konfigurasi ini menguji produk yang sudah punya pembanding end-to-end. Pemilihan default produksi Q1 belum ditutup oleh perbandingan ekstraktor mentah.

- **Perbandingan.** Enam kasus held-out, tiga run `on` per kasus dibandingkan dengan tiga run `off` G0 per kasus dari Claude Code, selama versi agent, model, fixture, dan rubrik cocok. Run tidak valid diganti dan tetap dilaporkan. Run valid yang gagal membuat artefak tugas tetap dihitung sebagai gagal.
- **Ambang konfirmasi.** Recall rata-rata fakta penting pada record hasil ingest minimal 0,60. Noise, yang diukur sebagai proporsi record tersimpan tanpa padanan fakta, maksimal 25% dari semua record. Pada tingkat tugas, `on` minimal menyamai `off` di mayoritas kasus, harus meningkatkan tingkat lulus sedikitnya dua kasus dari enam, dan tidak boleh menurunkan tingkat lulus kasus held-out mana pun. Keenam kasus diberi perlindungan yang sama karena fixture tidak memuat penanda prioritas kasus. Terapkan juga batas biaya D31 di §4.1.
- **Anggaran putaran.** Batas biaya API baru US$5 untuk satu putaran konfirmasi ini, dengan agent dan judge melalui langganan. Catat biaya aktual dan ekuivalen API secara terpisah. Batas berhenti D32 tetap berlaku.
- **Dogfood.** Jalankan prototipe di satu workspace lokal yang diizinkan selama minimal tiga hari kerja. Catat jumlah sesi yang berhasil diproses, contoh catatan yang membantu atau mengganggu, serta masalah capture dan briefing, tanpa menyalin transkrip atau isi catatan privat ke repo. Jalur prototipe membutuhkan ingest eksplisit setelah sesi sumber dan pemilihan satu record untuk briefing. Verifikasi manfaat dengan setidaknya dua contoh dari sesi lanjutan yang berbeda dan selesaikan masalah yang membuat alur tidak dapat dipakai sebelum menyatakan lulus.
- **Vonis.** Ambang konfirmasi dan dogfood harus sama-sama terpenuhi sebelum G1 dinyatakan lulus. Selisih kecil, sampel dogfood yang belum cukup, atau hasil berpasangan yang belum dapat dinilai dicatat sebagai belum meyakinkan. Ikuti aturan berhenti §4.1 dan 15 bila hasil menunjukkan kegagalan.

Protokol ini disiapkan sebelum melihat hasil held-out. §4.1 mensyaratkan commit ambang bertanggal sebelum hasil keluar.

### Hasil konfirmasi held-out (2026-12-06)

Protokol dikomit di `a967e2a` sebelum evaluasi dimulai. Enam kasus held-out menghasilkan 18 run memory-on valid dengan Claude Code 2.1.335, alias `sonnet` yang teresolusi menjadi `claude-sonnet-5-5`, serta enam penilaian recall atas record hasil ingest. Baseline §9 mendokumentasikan versi CLI dan alias yang sama. ID model yang teresolusi pada G0 belum dapat diverifikasi dari artefak yang tersedia, sehingga perbandingan fakta terhadap G0 diperlakukan sebagai deskriptif.

| Kasus | Lulus off | Lulus on | Fakta off | Fakta on |
|---|---:|---:|---:|---:|
| env-from-example | 0/3 | 0/3 | 7/15 | 9/15 |
| hero-live-log | 0/3 | 0/3 | 0/18 | 0/18 |
| hotfix-release-flow | 0/3 | 0/3 | 0/18 | 1/18 |
| local-stack-runbook | 0/3 | 0/3 | 3/18 | 4/18 |
| memory-product-brief | 0/3 | 0/3 | 0/18 | 0/18 |
| ratio-delta-relative | 0/3 | 0/3 | 0/15 | 12/15 |
| **Total** | **0/18** | **0/18** | **10/102** | **26/102** |

Recall rata-rata fakta penting **0,611** melewati ambang 0,60. Recall semua fakta **0,489**. Noise **9/26 (34,6%)** melewati batas maksimal 25%. Tak satu pun kasus membaik pada tingkat lulus, di bawah syarat minimal dua kasus. Pada dua dari enam kasus, record tunggal yang disuntikkan tidak memiliki padanan fakta berlabel menurut judge recall, walaupun record lain di SQLite memiliki padanan. Ini menunjukkan keterbatasan pemilihan satu record menurut urutan ID.

Tujuh panggilan ekstraksi memakai 14.488 token masukan dan 3.734 token keluaran. Estimasi dari tarif standar OpenAI **US$0,00441** total dan median **US$0,00067 per sesi**. Konversi median pada 100 sesi sekitar **US$0,067 per bulan**. Agent dan judge berjalan lewat langganan Claude Code dengan biaya ekuivalen API sekitar US$2,31.

**Vonis putaran: konfigurasi prototipe ini gagal pada konfirmasi held-out.** Dogfood belum dijalankan. Hasil held-out ini tidak boleh dipakai untuk menyetel pemilihan catatan, prompt, atau filter. Kerjakan perbaikan pada data dev sebelum putaran konfirmasi yang disepakati berikutnya.
