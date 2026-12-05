# 09 — Tim dan sinkronisasi

> Status: v0.2, disetujui 2026-12-05 (D49). Layanan hosted; "sinkronisasi" berarti klien (device) dan layanan, bukan merge git.

## 1. Akun, perangkat, dan peran
| Peran | Boleh |
|-------|-------|
| **owner** | Semuanya, termasuk anggota, retensi, penyedia, hapus workspace, menaikkan trust |
| **member** | Membaca, menulis (capture/eksplisit), koreksi, review inbox, menaikkan trust ke `verified` bila diizinkan owner |
| **viewer** | Hanya membaca |

- Setiap perangkat didaftarkan dan memegang **token bercakupan satu pengguna** yang dapat dicabut. Token tidak berlaku lintas workspace di luar keanggotaan pengguna.
- Metode autentikasi pengguna (email/OAuth/SSO) adalah pertanyaan terbuka (16).

## 2. Cakupan memory
| Cakupan | Siapa melihat | Contoh |
|---------|---------------|--------|
| `workspace` | Seluruh anggota | Keputusan arsitektur |
| `private` | Hanya pembuatnya, di workspace itu saja | Catatan yang tidak ingin dilihat anggota lain |
| `personal` | Hanya pemilik; hanya `preference` netral proyek; disertakan di semua workspace miliknya (evidence terkunci di workspace asal) | "Saya lebih suka diff kecil" |
| sesi | Hanya sesi berjalan (tidak disimpan sebagai record) | Konteks sementara |

Sesi dapat ditandai `visibility=private` (record turunannya otomatis `scope=private`), dan record dapat diberi `scope=private` langsung (03 §2.4). Anggota dapat menolak sesinya direkam (incognito, 14).

## 3. Atribusi
Setiap record dan evidence menyimpan siapa (pengguna) dan lewat apa (agent, device, web). Perubahan penting (ubah trust, supersede, hapus, ekspor) dicatat di `audit_event`. Atribusi mendukung penelusuran dan audit, bukan penilaian kinerja.

## 4. Klaim tugas
Mencegah dua orang/agent mengerjakan hal yang sama.

- `aimem_claim(task_key)` → membuat lease dengan `expires_at` (usulan 2 jam) dan `heartbeat`.
- Bila sudah dipegang pihak lain: agent diberi tahu siapa pemegangnya dan **berhenti serta melapor ke pengguna**.
- Heartbeat memperpanjang lease selama sesi aktif; lease habis otomatis bila tidak ada heartbeat.
- `aimem_release`, atau handoff akhir sesi, melepas klaim milik sesi itu.
- Klaim bersifat saran terkoordinasi, bukan kunci keras; pemilik dapat mengambil alih lease yang kedaluwarsa.

## 5. Konkurensi dan konflik
| Situasi | Perlakuan |
|---------|-----------|
| Dua sesi paralel menulis ke workspace yang sama | Aman: record independen; dedupe/merge menyatukan duplikat |
| Dua sesi memperbarui record yang sama | Penguncian optimistik (`version`); yang kalah mengambil ulang dan menerapkan ulang |
| Dua keputusan bertentangan | Keduanya tetap ada; yang baru menandai `supersedes` bila jelas, selain itu `unverified` + flag review |
| Perubahan makna | Lewat supersede, bukan edit diam-diam |

## 6. Sinkronisasi klien
- Klien menarik perubahan sejak kursor terakhir (record baru/berubah di workspace-nya) untuk mengisi cache baca lokal.
- Penulisan selalu lewat spool → unggah (04, 11); tidak bergantung pada koneksi saat itu.
- Pembaruan langsung (push) bersifat opsional dan datang belakangan; polling berkala cukup untuk awal.

## 7. Trust dan review bersama
- Hasil otomatis tidak otomatis menjadi `verified`. Anggota berizin menaikkan trust lewat inbox review (14).
- Tindakan menaikkan trust, hapus, dan ekspor dicatat di audit.
- Owner dapat menetapkan kebijakan: mis. record dari anggota baru tetap `auto` sampai ditinjau.
