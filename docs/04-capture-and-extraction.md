# 04 — Capture dan ekstraksi

> Status: v0.2, disetujui 2026-12-05 (D49). Ini bagian yang menyelesaikan masalah "agent tidak mencatat": penangkapan dilakukan sistem dari jejak sesi, bukan oleh agent.

## 1. Titik penangkapan

| Peristiwa | Claude Code | Codex | Tindakan |
|-----------|-------------|-------|----------|
| Awal sesi | hook `SessionStart` | hook `SessionStart` | Daftarkan session, suntik briefing dari cache lokal |
| Prompt pengguna | hook `UserPromptSubmit` | hook `UserPromptSubmit` | Tambah prompt ke spool, suntik record relevan (leksikal lokal) |
| Sebelum konteks dipadatkan | hook `PreCompact` | hook `PreCompact` | Flush spool, picu ekstraksi (detail hilang saat compaction) |
| Akhir giliran | hook `Stop` | hook `Stop` | Tambah delta ke spool |
| Akhir sesi | hook `SessionEnd` | hook `SessionEnd` (terverifikasi di `codex exec`; TUI dicek saat dogfooding, 06 §5.1) | Flush akhir, picu ekstraksi |
| Kapan pun | **daemon** memantau file transkrip | **daemon** memantau log sesi | Menangkap yang terlewat (crash, kill, tanpa hook) |

**Hook adalah jalur utama; daemon adalah jaring pengaman.** Yang terdokumentasi dan stabil dari agent adalah *masukan hook* (`session_id`, `transcript_path`, `cwd`, teks prompt). Format file transkrip **tidak** terdokumentasi dan sering berubah. Maka:
- Hook mengandalkan masukan hook, dan membaca delta dari `transcript_path` yang diberikan hook memakai pembaca toleran yang sama dengan daemon (kursor lokal per file). Bila delta besar atau melewati anggaran waktu, hook hanya mencatat penunjuk ke spool dan daemon yang membaca.
- Daemon menangkap yang terlewat (crash, kill, hook tidak jalan) dengan parser toleran yang gagal terkontrol (06 §7).
- Dedupe memakai **hash isi per turn** (`turn_key`, 03 §6), bukan offset file.

Prompt pengguna adalah sinyal bernilai tinggi (koreksi, preferensi, "jangan pakai X"). Selalu ditangkap kecuali incognito.

### 1.1 Capture lokal dari Claude Code (M1)

Pada Linux dan macOS, pasang perintah `/path/ke/aimem-hook capture claude-code` sebagai hook `Stop` dan `SessionEnd` dengan `timeout` 2 detik (D53). Perintah membaca JSON dari stdin dan selalu keluar dengan kode 0. Dalam irisan awal, ukuran masukan dibatasi 64 KiB dan waktu baca 25 ms. Satu pemanggilan membaca paling banyak 256 KiB delta dari transkrip biasa dengan jalur absolut. Baris parsial menunggu pemanggilan berikutnya. Baris yang melebihi satu jendela dilewati oleh adapter. Pembacaan lanjutan mengikuti kursor pada `Stop` atau `SessionEnd` berikutnya. `SessionEnd` melakukan satu pembacaan akhir yang berbatas dan mengikuti aturan fail-open yang sama. Ekstraksi tetap berjalan terpisah dari hook. Sesi dengan keluaran lebih dari satu jendela per giliran dapat tertinggal sampai pembacaan cadangan daemon tersedia. Jika anggaran waktu habis, kursor tidak dimajukan agar delta dapat dicoba lagi. Event dengan ID sesi berbeda dilewati saat memindai transkrip sesi terpilih.

Direktori data diambil dari `AIMEM_DATA_DIR` absolut, lalu `XDG_DATA_HOME/aimem`, lalu `~/.local/share/aimem`. Spool berada di `capture/<session_id>/spool/` di bawah direktori data. `AIMEM_OFF=1` menulis penanda lokal `incognito` di direktori sesi, di luar spool. Pemanggilan berikutnya untuk sesi tersebut melewati pengambilan data. Sesi dengan `AIMEM_INTERNAL=1` dilewati sebelum membaca masukan.

Capture membuang blok memori dan mengganti secret yang terdeteksi oleh pola atau ambang entropi. Atur `AIMEM_TOOL_OUTPUT=drop|errors|full` pada perintah hook untuk workspace terkait (D63). Bila variabel tidak disetel, hook memakai `errors`. Nilai yang tidak dikenal memakai `drop`. Pengelolaan retensi spool dan pembacaan cadangan oleh daemon ditangani di irisan berikutnya.

Uji langsung di Linux (2026-12-05) memakai satu sesi Claude Code Haiku dengan dua giliran sintetis. Hook `Stop` menerbitkan dua segmen berisi masing-masing dua event dengan kunci yang tidak berulang. Uji memakai langganan dengan biaya setara API sekitar US$0,00159. Konfigurasi, transkrip, dan spool uji tersimpan di direktori sementara yang dibersihkan setelah uji.

## 2. Penyaringan sebelum keluar dari device
Urutan, semuanya **di device**, sebelum spool diunggah:
1. **Incognito?** Bila ya, tidak ada yang ditulis.
2. **Hapus suntikan aimem sendiri:** semua blok `<aimem-memory>…</aimem-memory>` dibuang dari turn sebelum spool, supaya memory tidak diekstrak ulang dari kutipan dirinya sendiri (agent dapat mengutipnya, dan agent tertentu mencatat teks suntikan di transkrip). Dilakukan oleh hook **dan** daemon (tes kontrak memastikan keduanya melakukannya). Server mengulang pembersihan yang sama, dan ekstraktor diperintah mengabaikan kutipan record ber-`ref rec_…`.
3. **Saring keluaran tool menurut level** (dapat disetel per workspace):

   | Level | Isi | Catatan |
   |-------|-----|---------|
   | `drop` | Nama tool dan ringkasan opsi numerik/boolean yang diizinkan | Paling murah; berisiko kehilangan "attempt gagal" |
   | `errors` (**default awal**) | `drop` + pesan error hingga 512 karakter + path dari argumen tool yang diizinkan | Menjaga sinyal kegagalan |
   | `full` | `errors` + hasil sukses, dengan batas 2.048 karakter untuk setiap hasil | Paling mahal dan paling banyak memuat secret; tetap lewat pindai |

   Prompt pengguna dan teks agent selalu dipertahankan. Level default dikunci setelah ablation recall vs biaya di M1 (13 §4.2). Perubahan level berlaku pada delta berikutnya. Segmen yang sudah tertulis tetap memakai level saat ditangkap. Jika transkrip ditulis ulang setelah perubahan level, turn hasil tool bisa memperoleh kunci baru karena isi tersaringnya berbeda. Metadata argumen tersimpan di spool. Perbandingan empiris dampaknya pada ekstraksi masih akan dilakukan.
4. **Pindai secret** (aturan pola + entropi). Temuan diganti penanda `[REDACTED:<jenis>]`. Pindai kedua dilakukan di server (10 §3).
5. **Pembatasan ukuran** per event dan per sesi.
6. **Aturan pengecualian** per workspace (mis. folder atau pola yang tidak boleh ditangkap).

Benchmark release Linux memakai 50 pengukuran dan 5 pemanasan. Start hook dengan satu kueri FTS5 memiliki median 3,05 ms. Capture `Stop` pada level `full` dengan input sintetis 22.210 byte memiliki median 5,76 ms dan p95 9,16 ms.

## 3. Pipeline ekstraksi

```
spool ─► ingest_item ─► potong ─► [LLM: kandidat] ─► validasi ─► dedupe/merge ─► record+evidence ─► indeks
```

1. **Potong**: jendela giliran (target ukuran dan tumpang-tindih dapat dikonfigurasi). Ekstraksi bertahap per potongan, bukan menunggu sesi panjang selesai.
2. **Lewati sesi sepele**: sesi/potongan yang sangat pendek atau hanya tanya-jawab tanpa keputusan/aksi dilewati (aturan heuristik, bisa disetel).
3. **Panggil LLM** dengan instruksi + skema keluaran JSON (§4). Konteks tambahan: ringkasan workspace dan beberapa record terdekat yang sudah ada (agar tidak menulis ulang yang sama).
4. **Validasi** kandidat:
   - Skema valid; tipe termasuk enum 03.
   - `evidence.excerpt` harus substring potongan sumber (anti-halusinasi). Tanpa bukti valid → buang.
   - Judul/isi tidak memuat secret yang lolos (pindai ulang).
   - Setiap evidence diberi `origin` (`user`/`agent`/`tool`) sesuai turn asalnya. **`trust=auto` hanya bila ada ≥ 1 evidence `origin=user`**; record yang buktinya hanya teks agent atau keluaran tool menjadi `unverified` (03 §2.3). Sejalan dengan aturan "spekulasi agent tidak dicatat".
5. **Dedupe/merge** (§5).
6. **Simpan** record + evidence + `extractor_version`; kandidat `confidence` rendah → `trust=unverified` dan masuk inbox review (14).

Idempoten: turn diterima satu kali berdasarkan `turn_key` (03 §6); ekstraksi memakai kunci `(workspace_id, chunk_hash, extractor_version)`. Ekstraksi ulang setelah ekstraktor membaik dimungkinkan selama transkrip mentah masih ada (07 §5).

### 3.1 Ekstraksi lokal awal

Jalankan `aimem ingest-local <data-dir-absolut> <workspace-id> <session-id> prompts/extract/v0.md` pada sesi yang sudah selesai. Pilih ID workspace tujuan secara eksplisit. Perintah mengirim event tersaring dari spool sesi terpilih ke API OpenAI menggunakan `OPENAI_API_KEY` dan kandidat model pilot `gpt-4o-mini`, lalu menyimpan hasil di `<data-dir>/local.sqlite3`. Sesi bertanda incognito dilewati.

Perintah memproses segmen terbit sesuai urutan. Data, bukti, dan kunci idempotensi dikomit per segmen. Teks spool disaring ulang sebelum dikirim. Panggilan provider berlangsung di luar transaksi SQLite. Jika provider gagal atau JSON rusak, segmen belum dianggap selesai. Token yang dilaporkan provider dicatat terpisah meski JSON ditolak. Dua proses yang memulai segmen yang sama secara bersamaan bisa sama-sama memanggil provider, tetapi SQLite hanya menyimpan turn dan record sekali. Perintah dapat diulang untuk melanjutkan tanpa memanggil provider lagi untuk turn yang sudah dikomit. Versi ekstraktor menyertakan model dan hash file prompt. Ekstraksi lokal awal memakai prompt pilot yang sama (D54, D62). Skema v0 diterapkan parser dan keputusan skema prompt berikutnya mengikuti §4.

Smoke test API M1 memakai satu segmen sintetis dari hook `Stop`, prompt pilot v0, dan satu panggilan `gpt-4o-mini`. SQLite menyimpan satu record `unverified` dengan kutipan yang cocok dengan teks pengguna. Penggunaan tercatat 220 token masukan dan 105 token keluaran, sekitar US$0,000096 pada tarif standar model. Judge dan pengulangan API tidak dijalankan. [Tarif model](https://developers.openai.com/api/docs/models/gpt-4o-mini)

## 4. Kontrak instruksi ekstraksi
Instruksi dan skema keluaran disimpan sebagai **file data berversi**, dimuat saat runtime, dan versinya dicatat di setiap hasil (17 §1.1).

**Layak dicatat:**
- Keputusan beserta alasan dan alternatif yang ditolak.
- Koreksi/larangan dari pengguna ("jangan pakai Redis, tidak mau tambah infra").
- Pendekatan yang dicoba dan **gagal**, beserta penyebabnya.
- Fakta atau batasan yang tidak jelas dari kode/dokumen ("butuh Postgres ≥ 9.5").
- Preferensi kerja yang disebut sambil lalu.
- Status kerja yang belum selesai, kendala, langkah berikutnya.
- Masalah dan penyebabnya (insiden).

**Tidak dicatat:**
- Hal yang bisa dibaca langsung dari kode atau dokumen.
- Basa-basi, langkah rutin, isi file yang diedit, hasil perintah.
- Spekulasi agent yang tidak dikonfirmasi pengguna atau hasil kerja.
- Secret, kredensial, data pribadi.

**Keluaran** (per kandidat): `type`, `title`, `body`, `confidence`, `ttl_class`, `tags`, `paths?`, `evidence: {excerpt, locator}`, `supersede_hint?`.

**Contoh**
Masuk:
> User: jangan pakai Redis queue, kita nggak mau nambah infra. Pakai tabel jobs di Postgres aja
> Agent: … tes gagal di CI karena Postgres 9.4 belum mendukung `SKIP LOCKED`. Saya upgrade image CI ke 12.

Keluar:
```json
[
 {"type":"decision","title":"Antrean job memakai tabel Postgres, bukan Redis",
  "body":"Upload gambar dipindah ke background job. Redis ditolak: tidak mau menambah infra.",
  "confidence":0.95,"ttl_class":"none",
  "evidence":{"origin":"user","excerpt":"jangan pakai Redis queue, kita nggak mau nambah infra"}},
 {"type":"fact","title":"Antrean job butuh SKIP LOCKED (Postgres ≥ 9.5)",
  "body":"Image CI semula 9.4 sehingga tes gagal; CI dinaikkan ke 12.",
  "confidence":0.9,"ttl_class":"long",
  "evidence":{"origin":"agent","excerpt":"tes gagal di CI karena Postgres 9.4 belum mendukung SKIP LOCKED"}}
]
```

Akibat aturan asal bukti: record pertama `trust=auto` (bukti dari pengguna), record kedua `trust=unverified` (bukti hanya teks agent) sampai pengguna mengonfirmasi atau meninjaunya di inbox. Dampaknya pada recall dan hasil tugas diukur (13 §4.2).

## 5. Dedupe dan merge
Untuk tiap kandidat: ambil top-k record serupa (embedding + lexical, filter workspace) lalu putuskan:

| Hasil | Tindakan |
|-------|----------|
| Baru | Buat record |
| Duplikat | Tidak buat record baru; tambahkan evidence ke yang ada |
| Pembaruan | Versi baru dari record yang ada (melengkapi) |
| Pengganti | Record baru `supersedes` yang lama (keputusan berubah) |
| Konflik tidak jelas | Buat sebagai `unverified` dan tandai untuk review manusia |
| Cocok dengan `rejection` (03 §10) | Buang; jangan dibuat ulang |

Keputusan dibuat dengan aturan ambang kemiripan + (bila ambigu) satu panggilan LLM. Ambang adalah usulan awal yang disetel lewat evaluasi (13).

**Penjaga gema (echo guard).** Hasil "Duplikat" menambah evidence ke record yang ada, dan itu bisa menaikkan keyakinan secara palsu bila agent hanya mengutip memory yang barusan disuntikkan. Karena itu hook mencatat `ref` record yang disuntikkan ke spool (event `injected`), dan evidence dari turn yang menyusul suntikan record yang sama di sesi itu ditandai `echo=true` serta **tidak dihitung**, kecuali turn pengguna menambah informasi baru.

**Prototipe lokal (D65).** Jika workspace dan identitas file pada penanda briefing cocok dengan segmen spool, kutipan kandidat yang menyalin isi record yang disuntikkan setelah batas byte briefing dilewati. Untuk asal pengguna, hanya giliran yang seluruh teksnya merupakan pengulangan verbatim yang dilewati. Pendekatan ini membandingkan kutipan literal setelah normalisasi spasi dan escape markup. Kutipan di bawah 12 karakter tidak dipakai untuk menandai gema. Parafrase belum terdeteksi. Jika identitas file atau posisi tidak diketahui, bukti dipertahankan. Prototipe melewati kandidat gema sebelum penyimpanan sehingga tidak ada evidence baru untuk dihitung.


**Naik ke `auto` lewat merge dibatasi.** Bila sebuah record `unverified` tulisan agent dinilai duplikat oleh kandidat ekstraksi yang lahir dari turn pengguna, trust hanya naik bila dedupe menilai **badan** keduanya ekuivalen. Kandidat yang `body`-nya berbeda dari tulisan agent menjadi record terpisah, supaya bukti pengguna untuk satu klaim tidak "meminjamkan" kepercayaan ke klaim lain yang ditulis agent.

## 6. Jalur eksplisit
Selain otomatis, ada tool MCP dan CLI. Pemanggil MCP adalah **agent**, yang dapat disetir teks berbahaya dari halaman web atau file yang dibacanya. Maka tool MCP **tidak boleh menjadi pintu belakang** yang menghindari D20: satu panggilan tidak boleh menghasilkan record berprioritas tinggi untuk seluruh tim, atau menghapus.

| Tindakan | Agent via MCP | Manusia via CLI/web |
|----------|---------------|---------------------|
| `remember` | Record `trust=unverified`, `origin=agent`, `source_kind=manual`; muncul di inbox | `trust=verified`, `origin=manual` |
| `correct` | Membuat record `proposed` + proposal `supersede` (03 §11); record asal tetap `active` sampai manusia menerima | Langsung supersede (versi baru) |
| `forget` | Hanya `archived` untuk record **yang dibuat sesi itu sendiri**; untuk record lain membuat proposal `archive` | `archived`, atau hapus sungguhan (10 §6) |
| Naikkan ke `verified` | Tidak tersedia | Ya |
| Hapus sungguhan | Tidak tersedia | Ya |

Aturan tambahan:
- Kuota tulis per sesi untuk agent (usulan 20 panggilan) agar tidak bisa membanjiri inbox atau menyuntik massal.
- Pemindaian secret dan validator netralitas yang sama dengan ekstraksi.
- Semua panggilan tulis dicatat di audit beserta session dan agent.
- **Tidak ada jalur `user_quote`** (usulan P7 ditolak, D36): kecocokan substring hanya membuktikan teks itu ada, bukan bahwa pengguna mendukung klaim di `body`. "Ingat ini" dari pengguna ditangkap lewat ekstraksi biasa (turn pengguna → `origin=user`) atau CLI/web `aimem remember` oleh manusia; `aimem_remember` oleh agent tetap `unverified`.

Jalur ini pelengkap, tidak pernah menjadi syarat.

## 7. Jaminan
- Capture tidak pernah menunggu server atau LLM (11).
- Tidak ada data yang hilang karena kegagalan hilir: item tetap di spool/antrean sampai berhasil atau dibuang eksplisit.
- Sesi incognito tidak meninggalkan jejak di spool maupun server.
- **Daemon tidak dapat membaca environment agent** secara resmi. Hook yang membaca `AIMEM_OFF` mencatat penanda `incognito` untuk `session_id` itu secara lokal; daemon menghormatinya dan tidak pernah memproses transkrip sesi bertanda itu.
- **Sesi yang tidak pernah didaftarkan hook** (hook Codex belum dipercaya lewat `/hooks`, hook dimatikan, atau bug) **ditahan lokal dan tidak diunggah** (mungkin sesi incognito yang hook-nya tak sempat menandai). Agar kegagalan diam-diam seperti v1 ("tidak ada yang tercatat dan tak ada yang tahu") tidak terulang:
  - Masa simpan tahanan pendek (default usulan 7 hari), lalu dibuang dari antrean (transkrip aslinya tetap milik agent di disk).
  - **Peringatan aktif**: `doctor`, `aimem status`, dan baris status di awal sesi berikutnya (mis. `memory: 3 sesi terdeteksi tapi tidak terdaftar`). Bila hook agent itu sendiri mati, peringatan juga muncul lewat hook agent lain, `aimem status`, dan respons tool MCP (MCP bisa jalan saat hook tidak).
  - Satu perintah untuk menyelesaikannya: `aimem sessions adopt|discard`.
  - Opsi per workspace untuk **mengunggah otomatis** sesi tak terdaftar (default mati).
- Sesi yang dihasilkan oleh pemanggilan LLM/agent internal aimem (mode headless) diberi penanda `AIMEM_INTERNAL=1` dan **diabaikan** oleh hook, untuk mencegah loop (env ini sampai ke hook di kedua agent, 06 §5.1). Sesi internal berjalan tanpa persistensi bila memungkinkan. Jika transkrip diperlukan, adapter mengarahkan konfigurasi dan transkrip ke direktori internal di bawah direktori data aimem di luar akar pantauan. Daemon melewati path internal sebelum membaca, mendaftarkan, atau mengantrekan transkrip, termasuk bila path di akar pantauan mengarah ke direktori internal lewat symlink (D58). Run replay yang menguji memory tetap menggunakan konfigurasi sementara terisolasi dan hook eksplisit, tanpa penanda internal.
