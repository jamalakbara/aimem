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

`SessionEvent`: `{session_id, agent, ts, role: user|assistant|tool|system, text, tool?: {name, args_summary, error?}, locator}`.

## 3. Claude Code
| Aspek | Yang diketahui |
|-------|----------------|
| Hook | `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PreCompact`, `Stop`, `SubagentStop`, `SessionEnd` |
| Masukan hook | JSON di stdin: `session_id`, `transcript_path`, `cwd`, nama event |
| Keluaran ke konteks | Keluaran `SessionStart` dan `UserPromptSubmit` ditambahkan ke konteks (juga via JSON `additionalContext`) |
| Batas waktu hook | Ada field `timeout` (detik) per hook. **Nilai bawaan tidak terkonfirmasi** (sumber pihak ketiga saling bertentangan: 30/60/600) → selalu set eksplisit |
| `SessionStart` memblokir? | Diperlakukan **ya** (agent menunggu sebelum prompt pertama); ukur di M0 |
| Transkrip | JSONL di `~/.claude/projects/<folder-terenkode>/<session>.jsonl` (format tidak terdokumentasi) |
| MCP | Didukung |
| Konvensi | `CLAUDE.md` |

Hook yang dipakai: `SessionStart`, `UserPromptSubmit`, `PreCompact`, `Stop`, `SessionEnd`.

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
