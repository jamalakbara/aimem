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
| Masukan hook | JSON di stdin: `session_id`, `transcript_path`, `cwd`, `hook_event_name`, plus field per event (§5.1) ✔ |
| Keluaran ke konteks | Keluaran `SessionStart` dan `UserPromptSubmit` masuk ke konteks, baik stdout biasa maupun JSON `hookSpecificOutput.additionalContext` ✔ (§5.1) |
| Batas waktu hook | Field `timeout` (detik) per hook; hook `SessionStart` yang melewatinya dibunuh dan sesi lanjut ✔ (saat tepat hook dibunuh tidak terukur). **Bawaan untuk `SessionStart` > 90 detik** (hook tidur 90 detik tidak dibunuh; event lain tidak diuji) → selalu set eksplisit (D53) |
| `SessionStart` memblokir? | **Ya** ✔: `UserPromptSubmit` baru dimulai setelah hook selesai atau dibunuh (§5.1) |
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
| `SessionEnd` | **Ada** ✔ (terpicu di akhir `codex exec`, `reason = other`; keluar dari TUI interaktif belum diukur). Menurut sumber 0.172.0, `timeout` `SessionEnd` bawaan 1 detik dan dibatasi maksimal 3 detik, dan hook ini tidak bisa asinkron. Daemon tetap jaring pengaman untuk crash/kill |
| Lokasi konfigurasi | `hooks.json` atau tabel `[hooks]` di `config.toml` ✔ |
| Injeksi konteks | `additionalContext` ada; **batas `additionalContextLimit`**: teks melebihi batas disimpan ke disk dan hanya pratinjau yang dikirim ✔ → briefing harus di bawah batas. Pada `SessionStart` dan `UserPromptSubmit`, stdout biasa dan JSON `additionalContext` sama-sama sampai ke model ✔ (§5.1) |
| Kepercayaan hook | Hook project-lokal hanya dimuat bila layer `.codex/` project dipercaya; ada `/hooks` untuk meninjau/mempercayai hook baru atau berubah ✔ → instalasi harus memandu pengguna melewati langkah ini; `doctor` mendeteksi hook yang belum dipercaya. **Diamati di 0.172.0 (satu jalankan, tanpa log tersimpan):** hook dari `-c hooks.*` yang belum dipercaya tidak terpicu di `codex exec`, dan stderr tidak menyebut hook. Flag `--dangerously-bypass-hook-trust` mempercayai **semua** hook yang aktif untuk satu pemanggilan itu, termasuk hook dari konfigurasi pengguna, sistem, atau plugin; jadi pemakaiannya hanya untuk konfigurasi yang sumber hook-nya diperiksa (D53) |
| Hook bisa dimatikan | `[features] hooks = false` ✔ → `doctor` mendeteksinya |
| MCP | Didukung via konfigurasi Codex (`codex mcp`) |
| Konvensi | `AGENTS.md` |
| Transkrip | `transcript_path` di masukan hook menunjuk `~/.codex/sessions/YYYY/MM/DD/rollout-<waktu>-<id>.jsonl` ✔; **format tidak terdokumentasi dan sedang bermigrasi** (`migrate-rollouts`), parser di irisan berikutnya |

## 5. Matriks kemampuan

| Kebutuhan | Claude Code | Codex |
|-----------|-------------|-------|
| Briefing otomatis di awal sesi | `SessionStart` | `SessionStart` ✔ |
| Injeksi per prompt | `UserPromptSubmit` ✔ | `UserPromptSubmit` ✔ |
| Capture akhir giliran | `Stop` | `Stop` ✔ |
| Capture saat compaction | `PreCompact` | `PreCompact` ✔ |
| Capture akhir sesi | `SessionEnd` ✔ | `SessionEnd` ✔ (exec) |
| Capture tanpa hook | Daemon (parser toleran) | Daemon (parser toleran) |
| Tool MCP | Ya | Ya |

### 5.1 Hasil verifikasi hook (Q16, 2026-12-05)
Diukur dengan Claude Code 2.1.335 (`claude -p --model haiku`) dan Codex 0.172.0 (`codex exec`, reasoning rendah) di Linux. Hook ujinya hanya mencatat waktu dan nama field masukan, dan dipasang per pemanggilan (`--settings` / `-c hooks.*`) tanpa mengubah konfigurasi agent. Total ±36 jalankan singkat, memakai kuota langganan dan bukan anggaran eval. Satu jalankan per skenario, jadi angka waktu di bawah adalah pengamatan tunggal, bukan statistik. `scripts/hook-probe/run.py` menjalankan ulang semua skenario dan memberi PASS/FAIL per skenario (minta persetujuan dulu, karena menjalankan agent).

| Skenario | Claude Code | Codex |
|----------|-------------|-------|
| Event terpicu di sesi headless dengan satu panggilan tool | `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Stop`, `SessionEnd` | Sama, termasuk `SessionEnd` |
| Semua hook langsung selesai: jarak mulai `SessionStart` → mulai `UserPromptSubmit` | 3,5 detik | 0,04 detik |
| `SessionStart` tidur 5 detik (`timeout` 30): jarak yang sama | 5,3 detik; `UserPromptSubmit` dimulai setelah hook selesai | 5,1 detik; `UserPromptSubmit` dimulai setelah hook selesai |
| `SessionStart` tidur 10 detik, `timeout` 2 | Hook dibunuh (tidak pernah selesai); `UserPromptSubmit` dimulai 3,4–3,9 detik setelah hook mulai, jadi saat tepat hook dibunuh tidak terlihat; sesi lanjut normal | Hook dibunuh (dilaporkan `Failed`); `UserPromptSubmit` dimulai ±2,0 detik setelah hook mulai; sesi lanjut normal |
| `SessionStart` tidur 90 detik, tanpa `timeout` | **Tidak dibunuh**; prompt pertama tertunda 90 detik | **Tidak dibunuh**; prompt pertama tertunda 90 detik. Sumber 0.172.0: bawaan 600 detik untuk event selain `SessionEnd` |
| Hook exit 1 (`SessionStart`, `UserPromptSubmit`) | Sesi lanjut, jawaban normal | Sesi lanjut (dilaporkan `Failed`) |
| Konteks dari `SessionStart` / `UserPromptSubmit`, stdout biasa dan JSON `additionalContext` | Keempat kombinasi sampai ke model: kata sandi uji dijawab benar; tanpa hook konteks jawabannya `NONE` | Sama |
| Variabel lingkungan agent diwariskan ke hook | Ya (`AIMEM_INTERNAL=1` terlihat di hook) | Ya |

Dua jarak tanpa hook lambat itu mengisyaratkan bahwa di Claude Code `SessionStart` berjalan berbarengan dengan startup, sehingga hook yang cepat tidak terasa, sedangkan di Codex waktunya langsung menambah latensi. Ini **belum diukur** dengan jalankan berpasangan dan waktu peluncuran yang sama, jadi anggaran 11 §2 tetap mengasumsikan seluruh waktu hook menambah latensi.

Field masukan hook (selain `session_id`, `transcript_path`, `cwd`, `hook_event_name`):
- **Claude Code:** `source` (`SessionStart`), `prompt` (`UserPromptSubmit`), `tool_name`/`tool_input`/`tool_use_id` (+`tool_response`, `duration_ms` di `PostToolUse`), `last_assistant_message` (`Stop`), `reason` (`SessionEnd`), dan `prompt_id`, `permission_mode`, `effort`, `scratchpad_dir`.
- **Codex:** sama untuk `source`, `prompt`, `tool_*`, `last_assistant_message`, `reason`; tambahan `turn_id` (per giliran) dan `model`; `tool_response` berupa string.

Batasan:
- Hanya mode headless yang diukur. Perilaku di TUI interaktif (termasuk `SessionEnd` saat keluar dari Codex, dan `SessionStart` dengan `source` selain `startup`) diperiksa ulang saat dogfooding M1.
- Batas waktu hanya diuji pada `SessionStart`.
- `codex exec` menunggu stdin bila tidak ditutup, jadi harness harus memberi stdin kosong.
- Warisan env hanya menjawab sisi hook dari `AIMEM_INTERNAL`. Desain sisi daemon ditetapkan di D58 dan diimplementasikan di M2.

Cara menjalankan tiap agent secara headless untuk eval (argumen, isolasi, dan pembacaan laporan pemakaian) ada di adapter: `aimem-adapters::claude_code::headless` dan `aimem-adapters::codex::headless` (D54). Modul itu murni; harness yang menjalankan prosesnya.

## 6. Menambah agent baru
Implementasikan antarmuka adapter, tambahkan fixture transkrip **sintetis**, jalankan suite tes kontrak adapter. Tidak ada perubahan di core.

## 7. Menjaga dari perubahan format
- Tes kontrak adapter memakai fixture sintetis per versi agent yang didukung.
- `aimem doctor` memeriksa versi agent, hook terpasang dan dipercaya, dan mencoba membaca transkrip terbaru; melapor jelas bila format tak dikenali.
- Parser toleran: field tak dikenal diabaikan, event tak terurai dilewati dan dihitung.
- Sesi internal aimem (`AIMEM_INTERNAL=1`) selalu dilewati (04 §7).
- Kemampuan agent dicek ulang di M0 dengan versi yang terpasang, dan setiap kali versi agent berubah (`doctor` membandingkan dengan versi yang terakhir diverifikasi).
