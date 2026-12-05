# 14 — Kontrol pengguna dan UX

> Status: v0.2, disetujui 2026-12-05 (D49). Penangkapan otomatis hanya akan dinyalakan orang bila mereka percaya bisa melihat, mengoreksi, menghapus, dan mematikannya.

## 1. Prinsip
- **Transparan**: pengguna tahu apa yang direkam dan apa yang disuntikkan.
- **Mudah dikoreksi**: salah catat harus bisa dibetulkan dengan satu langkah.
- **Mudah dimatikan**: incognito tanpa mengubah konfigurasi.
- **Aman dipasang**: tidak mengubah konfigurasi agent tanpa persetujuan.

## 2. Instalasi
Dua langkah:
1. `aimem login` — autentikasi dan pendaftaran perangkat.
2. `aimem install claude` / `aimem install codex` — memasang hook (bila ada) dan konfigurasi MCP, serta daemon.

Aturan instalasi:
- Tampilkan **diff** perubahan pada file konfigurasi agent dan minta persetujuan.
- Buat **cadangan** file konfigurasi sebelum diubah; `aimem uninstall <agent>` mengembalikannya.
- Idempoten: menjalankan ulang tidak menggandakan hook.
- `aimem doctor` memverifikasi hasilnya dan menjelaskan masalah dengan bahasa jelas.
- Instalasi tidak mengaktifkan penangkapan di workspace sebelum pengguna memilih/menyetujui workspace-nya (08 §2).
- **Sinkron awal wajib** saat `install`/`use`: sinkron, interaktif, boleh lama, sekali (05 §6). Gagal (mis. offline) dilaporkan jelas.
- Untuk Codex, instalasi memandu pengguna melewati peninjauan hook di `/hooks` (hook project-lokal tidak jalan sebelum dipercaya); `doctor` mendeteksi hook yang belum dipercaya atau dimatikan (06 §4).

## 3. Mode incognito dan jeda
| Cara | Efek |
|------|------|
| `AIMEM_OFF=1` (variabel lingkungan) | Hook tidak menangkap dan tidak menyuntik di sesi itu |
| `aimem pause [durasi]` / `aimem resume` | Jeda global atau per workspace |
| Aturan pengecualian per workspace | Folder/pola yang tidak pernah ditangkap |
| Penandaan privat | Sesi/record tidak terlihat anggota lain (09 §2) |

Sesi incognito tidak meninggalkan jejak di spool maupun server (04 §7).

## 4. Transparansi
- **Satu baris status** di awal sesi, salah satu dari: `memory: 6 record disuntikkan`, `memory: cache kosong — sinkron di latar`, `memory: cache usang (3 hari)`, `memory: off`, atau `memory: 3 sesi terdeteksi tapi tidak terdaftar — jalankan aimem sessions`.
- `aimem sessions` menampilkan sesi tak terdaftar yang ditahan (default 7 hari); `aimem sessions adopt <id>|--all` mengunggahnya, `discard` membuangnya (04 §7).
- `aimem why <sesi|prompt>` menampilkan record apa yang disuntikkan dan alasannya (skor, filter) (11 §8).
- `aimem status`: workspace aktif, agent terpasang, spool, jeda, sesi terakhir.

## 5. Mengelola memory
| Tindakan | CLI | Web |
|----------|-----|-----|
| Lihat/cari record | `aimem search`, `aimem show <ref>` | Ya |
| Koreksi isi | `aimem correct <ref>` (membuat supersede/versi) | Ya |
| Hapus / lupakan | `aimem forget <ref>` | Ya |
| Naikkan trust | `aimem verify <ref>` | Ya |
| Tandai usang / validasi ulang | `aimem stale <ref>` / `aimem validate <ref>` | Ya |
| Lihat bukti dan riwayat | `aimem show <ref> --evidence` | Ya |
| Tulis catatan | `aimem remember "…"` | Ya |

## 6. Inbox review
Antrean untuk record yang perlu keputusan manusia: `unverified` (keyakinan rendah atau impor), konflik tak jelas, usulan konsolidasi, `stale=maybe`.

Tindakan per item: **terima** (naikkan trust), **edit**, **tolak** (`rejected`), **tunda**. Satu klik; tampilkan bukti di sampingnya. Untuk impor besar tersedia aksi massal berfilter.

## 7. Ekspor dan data
- `aimem export` → JSON Lines (record + evidence + riwayat) dan opsi markdown per record (03 §7).
- `aimem delete session|workspace` sesuai 10 §6.
- Pengguna dapat melihat penyedia LLM aktif dan retensi transkrip untuk workspace-nya.

## 8. Perintah CLI (usulan awal)
`login`, `install`, `uninstall`, `doctor`, `status`, `use`, `pause`, `resume`, `search`, `show`, `remember`, `correct`, `forget`, `verify`, `stale`, `validate`, `why`, `sessions`, `claim`, `release`, `import`, `export`, `delete`. Kontrak keluaran `--json` dan kode keluar dirancang saat M2 dan menjadi kontrak setelahnya.
