# 12 — Siklus hidup memory

> Status: v0.2, disetujui 2026-12-05 (D49). Tanpa ini, memory menumpuk dan basi, lalu agent mengambil keputusan lama dengan percaya diri. Nilai (TTL, ambang) adalah usulan awal untuk disetel lewat evaluasi (13).

## 1. Kelas peluruhan

| `ttl_class` | Contoh tipe | Perlakuan |
|-------------|-------------|-----------|
| `short` | `handoff` | Bobot turun cepat (hari); setelah handoff lebih baru ada, yang lama jarang disuntikkan |
| `medium` | `attempt`, status kerja | Bobot turun bertahap (minggu–bulan) |
| `long` | `fact`, `incident` | Bobot turun lambat; tandai basi bila bukti kontra |
| `none` | `decision`, `preference`, `overview` | Tidak meluruh oleh waktu; berubah hanya lewat supersede/pembaruan |

Peluruhan hanya menurunkan **peringkat**, tidak menghapus. Record tidak dihapus oleh peluruhan.

## 2. Deteksi basi (stale)

| Sinyal | Berlaku untuk | Hasil |
|--------|---------------|-------|
| File di `paths` berubah banyak sejak `commit_sha` | Kode | `stale=maybe` |
| File di `paths` hilang/diganti nama | Kode | `stale=maybe` (cek pelacakan nama) |
| Umur melewati batas kelas | Semua | `stale=maybe` |
| Bukti kontra: kandidat baru bertentangan | Semua | Supersede atau flag review |
| Agent/pengguna menandai usang | Semua | `stale=yes` |

- `stale=maybe/yes` tidak membuang record: disuntikkan dengan penanda `stale?` atau tidak sama sekali (aturan di 05), dan dikirim ke inbox untuk validasi.
- **Validasi ulang**: pengguna atau agent (dengan konfirmasi) menyatakan masih benar → `last_validated_at` diperbarui, `stale=no`.
- Ambang "berubah banyak" dibuat dapat dikonfigurasi dan diukur (13).

## 3. Supersede
- Keputusan/fakta yang berubah memakai rantai: record baru `supersedes` yang lama; yang lama menjadi `superseded` dan tidak disuntikkan (hanya kepala rantai).
- Riwayat rantai dapat ditelusuri di UI dan lewat `aimem_get`.
- Tidak ada penghapusan lewat supersede.

## 4. Konsolidasi berkala
Job terjadwal per workspace:
1. Temukan kelompok record yang sangat mirip → usulkan penggabungan (duplikat → satu record dengan semua evidence).
2. Rangkum kumpulan record lama berkelas `medium`/`long` yang banyak menjadi `overview` yang diperbarui (record sumber tetap, ditandai `archived` hanya setelah disetujui atau sesuai kebijakan).
3. Perbarui `overview` bila sudah menyimpang jauh dari record aktif.
Aturan: konsolidasi **tidak menghapus** apa pun; menghasilkan versi baru atau usulan ke inbox; setiap tindakan tercatat di audit. Untuk record `verified`, konsolidasi hanya mengusulkan, tidak menimpa.

## 5. Penolakan dan pembelajaran
Saat record ditolak manusia, `content_fingerprint`-nya dicatat di tabel `rejection` (03 §10). Dedupe/merge (04 §5) memeriksa tabel itu sebelum membuat record: kecocokan persis (hash) atau sangat mirip (ambang kemiripan embedding, usulan) → kandidat dibuang. Entri `rejection` ikut terhapus bila record atau workspace dihapus (10 §6). Penolakan juga menjadi data evaluasi (13).

## 6. Pembatasan pertumbuhan
- Batas jumlah record `active` per workspace untuk injeksi (briefing memilih, bukan menyuntik semuanya).
- Statistik pertumbuhan dan rasio duplikat/konflik tampil di UI sebagai sinyal kesehatan memory.
