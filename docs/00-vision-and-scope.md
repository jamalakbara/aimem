# 00 — Visi dan cakupan

> Status: v0.2, disetujui 2026-12-05 (D49)

## 1. Masalah

1. Agent tidak mengingat apa pun antar sesi. Konteks (keputusan, alasan, jalan buntu, status kerja) hilang saat sesi baru dimulai.
2. Konteks juga hilang saat **pindah device** atau **pindah agent** (Claude ↔ Codex), dan saat orang lain mengambil alih pekerjaan.
3. Pencatatan manual tidak bisa diandalkan. Pengalaman v1: agent sering **tidak mencatat** hal penting walau sudah diinstruksikan lewat `AGENTS.md`. Padahal prompt dan percakapan sesi memuat banyak hal yang layak dicatat (koreksi dari pengguna, pendekatan yang gagal, preferensi, keputusan yang disepakati lisan).
4. Fitur memory bawaan tiap agent terkunci pada agent itu dan tidak berbagi lintas agent atau tim.

## 2. Tujuan

| # | Tujuan | Ukuran keberhasilan |
|---|--------|---------------------|
| G1 | Hal penting dari sesi tertangkap **tanpa** disiplin agent | Recall fakta penting pada set evaluasi replay (13) |
| G2 | Memory yang disuntikkan membuat agent lebih baik | Hasil tugas dengan memory > tanpa memory (13) |
| G3 | Konteks ikut berpindah device dan agent | Sesi Codex memakai catatan dari sesi Claude dan sebaliknya |
| G4 | Berlaku untuk proyek kode dan non-kode, baru maupun berjalan | Workspace tanpa repo git berfungsi; impor proyek berjalan tersedia |
| G5 | Berjalan untuk solo dan tim | Workspace bersama dengan peran, atribusi, klaim tugas |
| G6 | Tidak memperlambat atau memblokir agent | Anggaran waktu hook terpenuhi; kegagalan = lanjut tanpa memory (11) |
| G7 | Pengguna memegang kendali dan data | Lihat/ubah/hapus/ekspor; mode incognito (14) |

## 3. Bukan tujuan
- Bukan produk chat dengan dokumen umum. Korpusnya adalah memory proyek.
- Bukan arsip percakapan. Yang disimpan permanen adalah catatan hasil olahan dan kutipan buktinya; transkrip mentah hanya sementara (07 §5).
- Bukan pengganti fitur memory bawaan agent. aimem melengkapinya, terutama lintas agent dan tim.
- Bukan indeks kode atau alat pencarian kode.
- Bukan alat manajemen tugas penuh. Klaim tugas hanya untuk mencegah pekerjaan ganda.

## 4. Pengguna
| Pengguna | Kebutuhan utama |
|----------|-----------------|
| Developer solo dengan beberapa agent/device | Lanjut kerja di mana pun tanpa menjelaskan ulang |
| Tim kecil | Konteks bersama, tahu siapa/agent mana memutuskan apa, tidak bentrok |
| Proyek non-kode (riset, penulisan, operasi) | Memory yang tidak bergantung pada repo |
| Orang baru di proyek berjalan | Onboarding cepat dari memory yang ada |

## 5. Pembeda (wedge)
Pembeda yang tidak mudah ditiru vendor agent: **lintas agent, lintas device, tim, dan non-kode**, ditambah **penangkapan otomatis** dan **bukti yang bisa ditelusuri** untuk tiap catatan. Jangan bersaing di "memory untuk satu agent".

Risiko pasar: vendor agent dan produk memory lain (mis. Mem0, Zep, Letta) dapat memperluas fitur mereka. Mitigasi: uji nilai lebih awal dengan dogfood dan 3–5 pengguna nyata sebelum membangun fitur tim besar (15, gerbang G1).

## 6. Prinsip
1. **Otomatis dulu.** Penangkapan tidak bergantung pada agent yang ingat mencatat. Jalur eksplisit tetap ada sebagai pelengkap.
2. **Fail-open.** Kegagalan komponen apa pun tidak boleh memblokir agent (11).
3. **Hasil otomatis adalah hipotesis.** Setiap catatan membawa keyakinan, bukti, dan tingkat kepercayaan (03).
4. **Pengguna memegang kendali.** Transparan, bisa dikoreksi, bisa dihapus, bisa dimatikan.
5. **Privasi sejak awal.** Penyaringan secret di sisi klien, isolasi tenant, penyedia LLM diungkapkan.
6. **Tidak terkunci.** Ekspor penuh, format terbuka, penyedia LLM dan agent dapat diganti.
7. **Memory adalah data, bukan instruksi.** Isi catatan tidak pernah diperlakukan sebagai perintah (10).
8. **Ukur sebelum memperluas.** Evaluasi ujung ke ujung adalah gerbang, bukan tambahan (13).
