# 07 — Penyedia LLM dan biaya

> Status: v0.2, disetujui 2026-12-05 (D49). Yang dimaksud "LLM" di sini adalah model yang dipanggil **layanan aimem** untuk ekstraksi (dan opsional dedupe ambigu/rerank/konsolidasi). Bukan Claude Code atau Codex yang kamu pakai bekerja.

## 1. Antarmuka
```ts
interface LLMProvider {
  id: string;                       // mis. "openai-compatible:<model>"
  complete(req: {
    system: string; user: string;
    schema?: JsonSchema;            // keluaran terstruktur
    maxOutputTokens: number;
    timeoutMs: number;
  }): Promise<{ json?: unknown; text?: string; usage: { inTokens: number; outTokens: number } }>;
}
interface EmbeddingProvider {
  id: string; dimensions: number;
  embed(texts: string[], kind: "document" | "query"): Promise<number[][]>;
}
```
Provider dipilih lewat konfigurasi per deployment dan dapat dioverride per workspace. Tugas berbeda boleh memakai model berbeda (ekstraksi murah, dedupe ambigu lebih kuat).

## 2. Pilihan penyedia

| Pilihan | Kelebihan | Kekurangan |
|---------|-----------|------------|
| **API model murah** (kelas kecil dari penyedia mana pun) | Kualitas baik, cepat, biaya terprediksi | Konten dikirim ke penyedia; perlu diungkapkan |
| **Model ByteDance** (Doubao/Seed via Volcano Engine atau BytePlus ModelArk) | Kandidat biaya rendah; API umumnya kompatibel OpenAI *(verifikasi)* | Lokasi data/region, kepatuhan, kepercayaan pelanggan; harus diungkapkan; uji kualitas pada bahasa campuran Indonesia-Inggris |
| **Model lokal di server kita** (mis. via server kompatibel OpenAI) | Data tidak keluar infrastruktur | Kualitas ekstraksi lebih rendah; biaya GPU |
| **Agent headless** (`claude -p`, `codex exec`) | Memakai langganan yang ada | Memakai kuota; lebih lambat; risiko loop hook (04 §7); tidak cocok untuk layanan hosted multi-pengguna |

Aturan pemilihan: **dipilih berdasarkan evaluasi** (13) pada sesi nyata yang sama, bukan reputasi. Syarat minimum: patuh skema JSON, paham bahasa campuran, latensi dan harga sesuai anggaran.

**Aturan ByteDance (D15):** model ByteDance boleh masuk evaluasi, tetapi **hanya dengan data sintetis**. Ia **tidak** menjadi default untuk data nyata sampai tinjauan hukum (10 §8) selesai, dan setelah itu hanya **opt-in per workspace**.

Konsekuensi hosted: penyedia LLM adalah *subprocessor* data pelanggan. Daftar penyedia aktif harus tercantum di kebijakan privasi, dan pelanggan dapat meminta penyedia tertentu dikecualikan (10 §7).

## 3. Kontrak keluaran
Penyedia diminta mengembalikan JSON sesuai skema 04 §4. Lapisan di atas provider memvalidasi, mencoba ulang terbatas pada keluaran rusak, dan menolak keluaran tanpa bukti valid.

## 4. Kontrol biaya
Biaya utama adalah **memproses** teks dengan LLM, bukan menyimpannya.

| Tuas | Efek |
|------|------|
| Saring keluaran tool di device (tiga level: `drop` / `errors` / `full`, 04 §2) | Pengurang input terbesar; tetapi tingkat penyaringan menentukan batas atas recall, jadi level default dikunci lewat ablation recall vs biaya (13 §4.2) |
| Ekstraksi bertahap per potongan | Hindari konteks raksasa sekaligus |
| Lewati sesi sepele | Hindari panggilan sia-sia |
| Model murah + mode batch (bila tersedia) | Ekstraksi tidak perlu real-time |
| Dedupe berbasis embedding dulu, LLM hanya untuk yang ambigu | Kurangi panggilan |
| Cache hasil per `(chunk_hash, extractor_version)` | Tidak mengekstrak ulang yang sama |
| Batas anggaran per workspace/hari | Pagar pengaman; fail ke antrean, bukan error |

Layanan mencatat penggunaan token per workspace dan per tugas untuk penetapan harga dan deteksi lonjakan.

## 5. Retensi transkrip (tiga tingkat)

| Tingkat | Isi | Disimpan |
|---------|-----|----------|
| 1. Record | Hasil ekstraksi | Permanen |
| 2. Evidence | Kutipan kecil sumber tiap record | Permanen |
| 3. Transkrip mentah | Seluruh sesi (setelah disaring secret) | **Sementara**; default usulan 14 hari, dapat dikonfigurasi per workspace; 0 = jangan simpan |

- Agent sudah menyimpan transkripnya di disk pengguna. Layanan menyimpan transkrip mentah (tersaring) **hanya selama jendela retensi** untuk ekstraksi ulang dan debugging, lalu menghapusnya.
- Sesi yang tidak menghasilkan record dapat dihapus lebih cepat.
- Retensi dan penghapusan mengikuti 10 §6.

Pertanyaan terbuka: default retensi, apakah `0` menjadi default untuk workspace sensitif (16).

## 6. Embedding
`EmbeddingProvider` terpisah dari `LLMProvider`. Model lokal kecil dan multibahasa sudah cukup untuk awal (hasil v1 di 18). Konten embedding tunduk pada aturan privasi yang sama dengan LLM.
