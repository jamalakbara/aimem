# 06 — Adapter agent

> Status: v0.2, disetujui 2026-12-05 (D49) (2026-12-04, diperbarui setelah verifikasi). Target awal: **Claude Code** dan **Codex**. Yang diverifikasi dari dokumentasi resmi ditandai; yang belum ditandai *(verifikasi di M0)*. Rujukan: [Codex hooks](https://developers.openai.com/codex/hooks), [Claude Code hooks](https://code.claude.com/docs/en/hooks).

## 1. Prinsip kontrak
| Hal | Status |
|-----|--------|
| **Masukan hook** (`session_id`, `transcript_path`, `cwd`, teks prompt) | Terdokumentasi dan relatif stabil → **dasar capture** |
| **Format file transkrip** kedua agent | **Tidak terdokumentasi dan sering berubah** (mis. Codex punya perintah `migrate-rollouts` untuk memigrasi format sesi lama) → dibaca dengan parser toleran, tidak dijadikan satu-satunya sumber |

Konsekuensi: hook adalah jalur capture utama; daemon hanya jaring pengaman (04 §1). Kegagalan parser tidak boleh menggagalkan sesi: event tak terurai dilewati dan dihitung, lalu dilaporkan `doctor`.

## 2. Tanggung jawab adapter
Satu adapter per agent. Hanya adapter yang boleh mengetahui format agent.

| Fungsi | Keterangan |
|--------|------------|
| `install()` / `uninstall()` | Menulis/menghapus konfigurasi hook dan MCP dengan diff, persetujuan, cadangan (14 §2); **menulis `timeout` eksplisit** di tiap hook (11 §2) |
| `hookInput(stdin)` | Menerjemahkan masukan hook menjadi `SessionEvent` + konteks |
| `hookOutput(briefing)` | Menyusun keluaran hook agar masuk ke konteks agent (`additionalContext`) |
| `readDelta(file, cursor)` | Membaca delta transkrip secara toleran → `SessionEvent[]` (dipakai hook dan daemon) |
| `locateTranscripts()` | Lokasi file transkrip (untuk daemon dan impor lama) |
| `capabilities()` | Hook/fitur yang tersedia, untuk `doctor` |

`SessionEvent`: `{session_id, agent, ts?, role: user|assistant|tool|system, text, tool?: {name?, call_id?, args_summary?, error}, locator}`. Definisi kontrak di 03 §12.

`readDelta` mengembalikan event, kursor berikutnya, tanda `reset`, dan statistik yang dilewati (baris rusak, terlalu besar, tipe/blok tak dikenal, thinking, sidechain, teks buatan alat). Satu panggilan membaca paling banyak 8 MiB. **Kursor** (disimpan lokal oleh pemanggil) berisi offset byte setelah baris utuh terakhir (baris yang belum selesai ditulis ditinggal), status *membuang sampai `\n`* untuk baris yang lebih besar dari batas baca (dihitung sekali, sisanya tidak pernah diurai ulang), identitas file (device + inode), dan sidik jari FNV-1a 64 byte terakhir sebelum offset. Bila file lebih pendek, identitasnya berubah, atau sidik jari tidak cocok (diganti atau ditulis ulang), pembacaan diulang dari 0 dan `reset` diset; event yang terulang dibuang dedupe `turn_key` (03 §6). Akses file lewat trait `TranscriptSource` agar dapat diuji tanpa disk.

## 3. Claude Code
| Aspek | Yang diketahui |
|-------|----------------|
| Hook | `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PreCompact`, `Stop`, `SubagentStop`, `SessionEnd` |
| Masukan hook | JSON di stdin: `session_id`, `transcript_path`, `cwd`, nama event |
| Keluaran ke konteks | Keluaran `SessionStart` dan `UserPromptSubmit` ditambahkan ke konteks (juga via JSON `additionalContext`) |
| Batas waktu hook | Ada field `timeout` (detik) per hook. **Nilai bawaan tidak terkonfirmasi** (sumber pihak ketiga saling bertentangan: 30/60/600) → selalu set eksplisit |
| `SessionStart` memblokir? | Diperlakukan **ya** (agent menunggu sebelum prompt pertama); ukur di M0 |
| Transkrip | JSONL di `~/.claude/projects/<folder-terenkode>/<session>.jsonl` (format tidak terdokumentasi). **Diamati di 2.1.335 (2026-12-05):** ±18 tipe baris; percakapan hanya di `user` dan `assistant`; `api-request-blob` mengulang pesan yang sama (wajib diabaikan); transkrip subagent ada di file terpisah `<session>/subagents/`, bukan di file utama. Pemetaan ke `SessionEvent`: §3.1 |
| MCP | Didukung |
| Konvensi | `CLAUDE.md` |

Hook yang dipakai: `SessionStart`, `UserPromptSubmit`, `PreCompact`, `Stop`, `SessionEnd`.

### 3.1 Pemetaan transkrip → `SessionEvent` (D52)
| Baris JSONL | Event |
|-------------|-------|
| `user`, isi string atau blok `text` | `role = user` |
| `user`, blok `tool_result` | `role = tool`: keluaran, `call_id` (`tool_use_id`), `error` (`is_error`) |
| `assistant`, blok `text` | `role = assistant` |
| `assistant`, blok `tool_use` | `role = tool`: `name`, `call_id`, `args_summary` |
| Blok `thinking`/`redacted_thinking` | Dilewati, dihitung (jumlah dan karakter) |
| Baris `isSidechain: true`; folder `subagents/` tidak dibaca | Dilewati, dihitung |
| Baris `isMeta` atau `isCompactSummary` (teks ditulis Claude Code, bukan manusia) | Teksnya dilewati dan dihitung; `tool_result` di baris itu tetap diambil |
| Tipe baris lain yang dikenal (`system`, `attachment`, `api-request*`, dll.) | Dilewati, dihitung per tipe |
| Tipe baris atau blok tak dikenal | Dilewati, dihitung terpisah (tanda format berubah, untuk `doctor`) |

Teks pengguna yang dibungkus tag buatan alat tanpa bendera (mis. keluaran perintah lokal) belum dibedakan di sini; itu tugas penyaringan 04 §2.

Fixture sintetis dan keluaran yang diharapkan (JSON, netral bahasa) ada di `fixtures/adapters/claude_code/2.1.335/`.

## 4. Codex
**Koreksi dari v0.1:** Codex (terpasang 0.172.0) **punya hook**; asumsi "hanya `notify`" tidak berlaku.

| Aspek | Status |
|-------|--------|
| Hook terdokumentasi | `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `PostToolUse`, `PreCompact`, `PostCompact`, `SubagentStart`, `SubagentStop`, `Stop` ✔ |
| `SessionEnd` | **Tidak ditemukan** di dokumentasi yang diperiksa *(verifikasi di M0)*; akhir sesi ditangkap lewat `Stop` + daemon (deteksi sesi diam) |
| Lokasi konfigurasi | `hooks.json` atau tabel `[hooks]` di `config.toml` ✔ |
| Injeksi konteks | `additionalContext` ada; **batas `additionalContextLimit`**: teks melebihi batas disimpan ke disk dan hanya pratinjau yang dikirim ✔ → briefing harus di bawah batas. Perilaku khusus `UserPromptSubmit` *(verifikasi di M0)* |
| Kepercayaan hook | Hook project-lokal hanya dimuat bila layer `.codex/` project dipercaya; ada `/hooks` untuk meninjau/mempercayai hook baru atau berubah ✔ → instalasi harus memandu pengguna melewati langkah ini; `doctor` mendeteksi hook yang belum dipercaya |
| Hook bisa dimatikan | `[features] hooks = false` ✔ → `doctor` mendeteksinya |
| MCP | Didukung via konfigurasi Codex (`codex mcp`) |
| Konvensi | `AGENTS.md` |
| Transkrip | Log sesi lokal; **format tidak terdokumentasi dan sedang bermigrasi** (`migrate-rollouts`) *(verifikasi di M0)* |

## 5. Matriks kemampuan

| Kebutuhan | Claude Code | Codex |
|-----------|-------------|-------|
| Briefing otomatis di awal sesi | `SessionStart` | `SessionStart` ✔ |
| Injeksi per prompt | `UserPromptSubmit` | `UserPromptSubmit` (verifikasi perilaku) |
| Capture akhir giliran | `Stop` | `Stop` ✔ |
| Capture saat compaction | `PreCompact` | `PreCompact` ✔ |
| Capture akhir sesi | `SessionEnd` | Tidak terkonfirmasi; `Stop` + daemon |
| Capture tanpa hook | Daemon (parser toleran) | Daemon (parser toleran) |
| Tool MCP | Ya | Ya |

## 6. Menambah agent baru
Implementasikan antarmuka adapter, tambahkan fixture transkrip **sintetis**, jalankan suite tes kontrak adapter. Tidak ada perubahan di core.

## 7. Menjaga dari perubahan format
- Tes kontrak adapter memakai fixture sintetis per versi agent yang didukung.
- `aimem doctor` memeriksa versi agent, hook terpasang dan dipercaya, dan mencoba membaca transkrip terbaru; melapor jelas bila format tak dikenali.
- Parser toleran: field tak dikenal diabaikan, event tak terurai dilewati dan dihitung.
- Sesi internal aimem (`AIMEM_INTERNAL=1`) selalu dilewati (04 §7).
- Kemampuan agent dicek ulang di M0 dengan versi yang terpasang, dan setiap kali versi agent berubah (`doctor` membandingkan dengan versi yang terakhir diverifikasi).
