# 10 — Keamanan dan privasi

> Status: v0.2, disetujui 2026-12-05 (D49). Karena layanan **hosted**, kita menyimpan data pelanggan (kode, keputusan bisnis, kadang secret yang lolos). Bagian ini harus direncanakan sejak awal, bukan ditambal belakangan. Aspek hukum di §8 perlu ditinjau ahli.

## 1. Aset dan ancaman

| # | Ancaman | Dampak | Kontrol utama |
|---|---------|--------|---------------|
| T1 | Secret/kredensial/data pribadi ikut tertangkap | Kebocoran | Pindai klien + server (§3), redaksi, aturan pengecualian, incognito |
| T2 | Kebocoran lintas tenant | Data satu pelanggan terlihat pelanggan lain | Row-level security, `workspace_id` wajib, tes isolasi (§2) |
| T3 | **Memory poisoning / prompt injection** lewat record | Agent semua anggota diarahkan oleh isi berbahaya | Provenance, trust, label data, izin (§4) |
| T4 | Anggota/dokumen berbahaya menanam "fakta" palsu | Keputusan salah | Atribusi, review, audit, kebijakan owner (09 §7) |
| T5 | Token perangkat dicuri | Akses ke workspace | Token per perangkat, dapat dicabut, masa berlaku, deteksi anomali |
| T6 | Penyedia LLM/embedding melihat konten | Paparan ke pihak ketiga | Pilihan penyedia, pengungkapan, pengecualian per pelanggan (§7) |
| T7 | Transkrip mentah tersimpan terlalu lama | Permukaan paparan membesar | Retensi pendek, bisa 0 (07 §5) |
| T8 | Akses internal berlebihan (operator) | Penyalahgunaan | Akses minimum, audit, enkripsi, prosedur akses terbatas |
| T9 | Hook/daemon dipakai sebagai vektor eksekusi | Kompromi device | Hook hanya meneruskan data; tidak mengeksekusi isi memory; instalasi dengan persetujuan |

## 2. Isolasi tenant
- Setiap tabel yang memuat data pelanggan memiliki `workspace_id`; **row-level security di database** memaksanya (bukan hanya di kode aplikasi).
- Konteks tenant ditetapkan dari token terautentikasi, tidak dari parameter klien.
- Tes otomatis: pengguna A tidak bisa membaca/menulis/mencari/mengekspor data workspace B melalui jalur apa pun (API, MCP, retrieval, ekspor, indeks vektor).
- Indeks vektor dan pencarian harus tunduk pada filter tenant yang sama.
- **Record `personal` adalah satu-satunya jalur lintas workspace**, dan dibatasi: hanya `preference`, badan netral proyek, evidence terkunci di workspace asal (03 §2.4). Tes isolasi mencakup: isi atau evidence workspace A tidak boleh muncul di briefing workspace B lewat record `personal`.

## 3. Penanganan secret
1. **Klien**: pindai (pola + entropi) sebelum menulis ke spool; ganti dengan `[REDACTED:<jenis>]`.
2. **Server**: pindai kedua sebelum LLM dipanggil dan sebelum record disimpan.
3. Record yang masih memuat secret setelah pindai ditolak.
4. Fixture dan evaluasi tidak boleh memuat secret atau transkrip nyata (19).
Pindai tidak sempurna; karena itu retensi transkrip pendek dan incognito tetap perlu.

## 4. Memory sebagai data, bukan instruksi
- Semua suntikan dibungkus dan dilabeli sebagai data referensi (05 §2).
- Isi record tidak pernah dieksekusi atau dipakai sebagai perintah oleh komponen aimem sendiri.
- Trust `verified` hanya dari manusia berizin; hasil otomatis tidak bisa menaikkan trust sendiri.
- **`auto` hanya bila ada ≥ 1 evidence `origin=user`** (turn manusia). Record yang buktinya hanya teks agent atau keluaran tool menjadi `unverified` (berlabel, prioritas rendah) sampai ditinjau, karena isinya dapat berasal dari halaman web atau file berbahaya yang diringkas agent (03 §2.3, 04 §3).
- **Tulis lewat MCP dibatasi** agar bukan pintu belakang D20: `remember` oleh agent selalu `unverified`; `correct` hanya mengusulkan; `forget` hanya mengarsipkan record milik sesi itu sendiri atau mengusulkan; `verified` dan hapus sungguhan hanya oleh manusia via CLI/web; kuota tulis per sesi; semua tercatat di audit (04 §6).
- Blok `<aimem-memory>` dibuang dari turn sebelum spool dan evidence "gema" tidak dihitung, agar memory tidak mengutip dirinya sendiri dan menaikkan keyakinan palsu (04 §2, §5).
- Setiap record menyimpan provenance (siapa, agent, sumber) dan evidence.
- Label dan provenance membantu tetapi **bukan jaminan**: pertahanan utamanya adalah izin, review, dan audit.
- Record dari impor/otomatis berkeyakinan rendah diberi penalti saat injeksi.

## 5. Enkripsi dan akses
- TLS di semua jalur. Enkripsi saat disimpan (database dan object store).
- Rahasia layanan di secret manager, bukan di kode/konfigurasi repo.
- Token perangkat: bercakupan pengguna, dapat dicabut per perangkat, masa berlaku, rotasi.
- **Enkripsi sisi klien penuh tidak ada di versi awal**: ekstraksi dilakukan LLM di server sehingga server harus membaca isi. Menjanjikannya akan menyesatkan.
- Akses operator ke data pelanggan dibatasi, dicatat, dan memerlukan alasan.

## 6. Penghapusan dan retensi
| Permintaan | Efek |
|------------|------|
| Hapus record | Record, evidence, embedding, versi, dan entri `rejection`-nya dihapus; entri audit tetap tanpa isi |
| Hapus sesi | Transkrip mentah dan evidence yang bersumber hanya dari sesi itu dihapus |
| Hapus workspace | Semua data workspace (termasuk indeks dan transkrip) dihapus, kecuali audit minimum yang diwajibkan |
| Hapus akun | Data pribadi dan keanggotaan dihapus; record workspace tetap dengan atribusi dianonimkan (kebijakan perlu diputuskan, 16) |
| Retensi | Transkrip mentah mengikuti jendela retensi (07 §5), dijalankan job terjadwal |
| Ekspor | Tersedia untuk pengguna/owner; dicatat di audit |

## 7. Penyedia LLM dan embedding sebagai subprocessor
- Daftar penyedia aktif dan wilayah datanya tercantum di kebijakan privasi (termasuk bila memakai model ByteDance atau lainnya).
- Pelanggan dapat meminta penyedia dikecualikan atau memakai penyedia tertentu.
- Penyedia yang belum lolos tinjauan hukum (termasuk ByteDance) bukan default untuk data nyata; hanya opt-in per workspace (D15).
- Hanya konten yang sudah disaring yang dikirim. Tidak ada konten pelanggan yang dipakai untuk melatih model pihak ketiga; syarat ini harus dipastikan di perjanjian/pengaturan tiap penyedia.

## 8. Hukum dan kepatuhan (perlu ditinjau ahli)
- Transkrip dapat memuat data pribadi pihak ketiga. Perlu dasar pemrosesan, kebijakan privasi, dan mekanisme hak subjek data (akses, hapus).
- Lokasi data dan transfer lintas negara bergantung pada wilayah penyimpanan dan penyedia LLM.
- Periksa ketentuan layanan agent (Claude Code, Codex) terkait membaca/menyimpan transkrip lokal pengguna.
- Sertifikasi (mis. SOC 2) tidak untuk awal, tetapi praktik log audit, akses, dan retensi dirancang agar kompatibel.

## 9. Kontrol pengguna terkait privasi
Incognito, aturan pengecualian per workspace, penandaan privat, hapus/ekspor, dan transparansi apa yang disuntikkan (14). Mode tim memerlukan persetujuan eksplisit anggota bahwa sesinya direkam ke workspace bersama.

## 10. Data lokal di perangkat dan pencabutan akses
Cache lokal (SQLite) berisi salinan record yang boleh dilihat pengguna, termasuk milik anggota lain di mode tim; spool berisi capture tersaring yang belum diunggah.

Kontrol v1:
- File cache dan spool berizin **hanya pemilik** (`0600` di Unix; ACL profil pengguna di Windows, karena `0600` tidak bermakna di sana).
- Cache **dihapus otomatis** saat daemon menerima 401/pencabutan token atau keanggotaan.
- **Usia maksimum cache offline** (usulan 30 hari): lewat batas itu cache dianggap kedaluwarsa, tidak lagi disuntikkan (status `memory: cache kedaluwarsa`), dan dihapus saat daemon berikutnya terhubung. Ini berbeda dari batas "cache usang" untuk status tampilan (05 §1, usulan 3 hari).
- Cache hanya memuat record yang boleh dilihat anggota itu (scope `private` anggota lain tidak pernah masuk, 03 §2.4).
- **Tanpa enkripsi sisi klien** di v1 (konsisten dengan §5); dokumentasi menyarankan enkripsi disk penuh milik OS.

**Risiko sisa yang diterima:** perangkat yang aksesnya dicabut **saat offline** tetap memegang cache (dan spool) sampai terhubung lagi atau melewati usia maksimum. Owner perlu tahu ini saat mengeluarkan anggota atau mencabut perangkat yang hilang; untuk laptop hilang, andalkan enkripsi disk OS.
