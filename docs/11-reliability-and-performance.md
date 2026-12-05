# 11 — Keandalan dan performa

> Status: v0.2, disetujui 2026-12-05 (D49). Aturan utama: **aimem tidak boleh membuat agent lebih lambat atau macet.** Aplikasi yang memperlambat kerja akan langsung dibuang pengguna.

## 1. Invarian
1. Hook **selalu exit sukses** (kode 0) dan tidak pernah menulis keluaran yang merusak sesi, apa pun kegagalannya.
2. **Hook tidak menyentuh jaringan.** Injeksi hanya membaca cache lokal yang diisi daemon secara asinkron; capture hanya menulis ke spool. Tidak ada yang menunggu LLM atau server.
3. **Penulisan (capture) tidak pernah menunggu jaringan**: hanya menambah ke spool lokal.
4. Tanpa server atau tanpa jaringan, agent tetap bekerja normal tanpa memory.

## 2. Anggaran waktu (usulan; ukur dan setel)

| Hook | Anggaran | Perilaku bila terlampaui |
|------|----------|--------------------------|
| `SessionStart` | ≤ 300 ms (baca cache) | Bila cache kosong atau rusak, lewati |
| `UserPromptSubmit` | p95 ≤ 100 ms (FTS lokal) | Lewati injeksi per-prompt |
| `PreCompact` / `Stop` / `SessionEnd` | ≤ 100 ms | Hanya append ke spool; pekerjaan lain oleh daemon |

**`SessionStart` memblokir agent** (agent menunggunya sebelum prompt pertama), jadi anggaran ini harus dipasang sendiri. Installer **selalu menulis `timeout` eksplisit** di tiap hook (D53), dan tidak mengandalkan nilai bawaan agent: untuk `SessionStart` bawaannya lebih dari 90 detik di kedua agent (Codex 0.172.0: 600 detik), dan `SessionStart` yang lambat menunda prompt pertama selama itu (diukur 2026-12-05, 06 §5.1). Anggaran di atas mengasumsikan seluruh waktu hook menambah latensi.

Hook dimulai cepat: tanpa dependensi berat, tanpa inisialisasi model, tanpa membuka koneksi yang tak perlu.

## 3. Spool dan unggah
- Spool lokal bersifat append-only dan terdiri dari segmen JSONL per sesi (03 §13, D61). Hook memakai lock sesi tanpa menunggu, menulis segmen sementara dengan izin 0600, menyinkronkan data file, lalu menerbitkannya dengan rename atomik. Segmen terakhir dengan checkpoint rusak atau baris akhir terpotong dipindahkan ke ekstensi `.corrupt` dan capture melanjutkan dari checkpoint sebelumnya. Segmen yang belum diterbitkan diabaikan dan diganti pada pemanggilan berikutnya. Kursor dan event dikomit bersama. Kunci idempotensi adalah `turn_key`. Saat daemon mulai mengonsumsi spool, checkpoint terakhir tiap sesi perlu dipertahankan sebelum segmen dibersihkan.
- `aimemd` mengunggah berkelompok dengan retry dan backoff eksponensial; server menolak duplikat berdasarkan kunci.
- Batas ukuran spool dan umur; saat penuh, buang event terlama **dengan peringatan** di `doctor`, bukan macet.
- Pemulihan: setelah crash, daemon melanjutkan dari offset terakhir dan memindai transkrip yang terlewat.

## 4. Cache baca dan offline
- Cache lokal (SQLite + FTS) menyimpan briefing terakhir per workspace dan salinan record yang boleh dilihat pengguna; **diisi daemon**, dibaca hook.
- Cache punya masa berlaku; briefing basah ditandai di status (`memory: cache`).
- Mode offline penuh: injeksi dari cache, capture ke spool, sinkron saat koneksi kembali.
- **Cache kosong atau usang:** sesi tetap berjalan normal; hook menampilkan status jelas dan memberi sinyal lokal ke daemon untuk sinkron di latar. Sinkron awal wajib dilakukan saat `install`/`use` (05 §6).
- **Sesi tak terdaftar** (hook tak jalan atau belum dipercaya) ditahan lokal dan diperingatkan aktif (04 §7); `doctor` memeriksanya.
- **Keamanan cache lokal:** izin file hanya pemilik, hapus otomatis saat token dicabut (401), usia maksimum cache offline (usulan 30 hari), dan risiko sisa untuk perangkat dicabut saat offline dicatat di 10 §10.

## 5. Circuit breaker
Berlaku untuk **daemon** (hook tidak memanggil server): setelah N kegagalan/timeout beruntun ke server, daemon berhenti memanggil server untuk periode jeda (usulan: 60 s, naik bertahap), hook terus memakai cache, dan spool menampung capture. Status ditampilkan di `aimem doctor`.

## 6. Layanan
- Ingest asinkron dengan antrean dan idempotensi; kegagalan LLM → coba ulang, tidak hilang.
- Pagar biaya per workspace; saat tercapai, item menunggu di antrean (bukan error ke klien).
- Pekerjaan lifecycle (12) berjalan di luar jalur kritis.
- Ketersediaan: hook tidak bergantung pada ketersediaan layanan 24/7; degradasi ke cache.

## 7. Uji kekacauan (wajib sebelum rilis)
| Skenario | Yang harus terjadi |
|----------|--------------------|
| Server mati | Agent normal; capture ke spool; tidak ada error terlihat |
| Server lambat (> anggaran) | Hook tidak terpengaruh; daemon backoff dan circuit breaker |
| Respons rusak/sampah | Diabaikan; exit 0 |
| Disk penuh / spool tak bisa ditulis | Hook exit 0; `doctor` melaporkan |
| Daemon mati | Hook tetap menulis; daemon pulih mengejar |
| Hook dipanggil dua kali / duplikat | Idempoten, tidak ada duplikat record |
| Proses di-kill saat menulis | Spool tidak korup; event setengah ditulis dibuang |
| Sesi internal aimem | Dilewati (tanpa loop) |

## 8. Observabilitas
- Log lokal terstruktur (hook, daemon) dengan rotasi; tidak memuat isi percakapan.
- Metrik: latensi hook (p50/p95), tingkat lewati/cache, ukuran spool, usia event tertua, tingkat gagal ekstraksi, token per workspace.
- `aimem doctor`: status agent/hook, versi, spool, kesehatan layanan, sesi terakhir, alasan injeksi dilewati.
- Penelusuran "kenapa agent tidak mendapat memory X": log pilihan retrieval per injeksi (record dipilih, skor, alasan), dapat dilihat pengguna (14 §4).
