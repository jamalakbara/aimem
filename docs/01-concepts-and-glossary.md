# 01 — Konsep dan glosarium

> Status: v0.2, disetujui 2026-12-05 (D49)

| Istilah | Arti |
|---------|------|
| **Workspace** | Unit memory: satu proyek (kode, non-kode, atau campuran). Semua record, anggota, dan konfigurasi hidup di dalamnya. Detail di 08. |
| **Session** | Satu sesi kerja dengan satu agent di satu device. Punya transkrip (milik agent, di disk pengguna). |
| **Transcript** | Jejak percakapan dan aksi sebuah session. Bahan baku ekstraksi; **bukan** memory itu sendiri. |
| **Record** | Satu catatan memory hasil olahan: tipe, judul, isi, status, trust, bukti. Kontrak di 03. |
| **Evidence** | Kutipan kecil dari transkrip (atau sumber impor) yang mendasari sebuah record. |
| **Capture** | Mengambil jejak sesi (via hook dan daemon) dan memasukkannya ke antrean lokal. |
| **Spool** | Antrean lokal append-only di device. Capture hanya menulis ke sini, tidak menunggu server. |
| **Extraction** | Mengubah potongan transkrip menjadi kandidat record terstruktur dengan LLM. |
| **Candidate** | Hasil ekstraksi sebelum melewati dedupe/merge. |
| **Dedupe/merge** | Membandingkan kandidat dengan record yang ada: baru, duplikat, pembaruan, pengganti, atau konflik. |
| **Supersede** | Record baru menggantikan yang lama. Yang lama tidak dihapus; statusnya menjadi `superseded`. |
| **Trust** | Tingkat kepercayaan: `verified` (dikonfirmasi manusia), `auto` (hasil ekstraksi berkeyakinan cukup), `unverified` (rendah atau diimpor, belum direview). |
| **Confidence** | Skor 0–1 dari ekstraktor untuk sebuah kandidat. Berbeda dari trust. |
| **Injection** | Menyuntikkan memory ke konteks agent (briefing awal sesi, hasil per-prompt, atau lewat tool MCP). |
| **Briefing** | Ringkasan memory berbatas token yang disuntikkan di awal sesi. |
| **Adapter** | Modul per agent yang menerjemahkan hook, format transkrip, dan konfigurasi agent itu ke antarmuka internal. |
| **Provider (LLM)** | Antarmuka yang dapat diganti untuk memanggil LLM ekstraksi/rerank. |
| **Stale** | Record yang kemungkinan sudah tidak sesuai kondisi sekarang (mis. file terkait berubah). Ditandai, tidak dibuang. |
| **Consolidation** | Proses berkala yang menggabungkan duplikat dan merangkum record lama tanpa menghapus riwayat. |
| **Claim** | Penguasaan sementara (lease) atas satu tugas oleh satu orang/agent untuk mencegah pekerjaan ganda. |
| **Incognito** | Mode di mana sesi tidak direkam sama sekali. |
| **Fail-open** | Bila ada kegagalan, agent tetap berjalan tanpa memory; tidak ada yang diblokir. |
| **Replay set** | Kumpulan tugas dari sesi nyata (dibersihkan) dengan daftar fakta penting, dipakai untuk evaluasi (13). |
| **Gerbang (G0, G1, G2, GX, GU, G3)** | Titik berhenti di roadmap yang menentukan lanjut, ubah arah, atau berhenti (13 §4, 15). G0: evaluasi siap. G1: memory membantu dengan biaya wajar. G2: retrieval memenuhi target. GX: lintas agent terbukti. GU: validasi pengguna luar. G3: validasi tim. |
| **GU (gerbang validasi pengguna luar)** | Orang di luar tim memakai build lokal ≥ 14 hari di proyek nyata. *Penuh* = ≥ 3 calon; *ringan* = 1–2 calon, hasilnya berlabel "bukti awal" (13 §4.3). Pemakaian pembuat sendiri bukan GU. |
| **M5 terbatas** | Bentuk M5 yang dibuka oleh GU "bukti awal": API, auth, sinkron perangkat, tanpa peluncuran luas dan tanpa fitur tim (15). |
| **`turn_key`** | Kunci idempotensi satu turn: rantai hash SHA-256 atas `session_id`, kunci turn sebelumnya, dan isi turn ternormalisasi (03 §6). |
| **Penjaga gema (echo guard)** | Aturan agar evidence dari turn yang menyusul suntikan record yang sama tidak dihitung, supaya memory tidak menaikkan keyakinannya sendiri (04 §5). |
| **Proposal** | Usulan perubahan dari agent atau sistem (supersede, arsip, promosi `personal`, konsolidasi) yang menunggu keputusan manusia; record usulan berstatus `proposed` (03 §11). |
| **Origin (evidence)** | Asal bukti: `user`, `agent`, `tool`, `import`, `manual`. `trust=auto` butuh minimal satu bukti `origin=user` (03 §2.3). |

## Pembedaan yang sering tertukar
- **Transcript vs record**: transkrip itu mentah dan sementara; record itu olahan dan permanen.
- **Confidence vs trust**: confidence dari mesin per kandidat; trust adalah status yang bisa dinaikkan manusia.
- **Superseded vs archived**: superseded punya pengganti; archived disimpan tapi tidak lagi dipakai.
- **MCP vs hook**: hook memberi otomatisasi di waktu tertentu; MCP memberi kontrol sesuai kebutuhan agent. Keduanya dipakai (06).
