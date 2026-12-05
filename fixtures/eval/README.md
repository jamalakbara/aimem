# fixtures/eval — replay set (sintetis)

Format kasus untuk evaluasi (docs/13 §1). Semua isi di sini **sintetis**: ditulis ulang dari sesi atau dokumen nyata dengan nama, domain, path, dan angka diganti. Sumber aslinya tidak dikomit (19, D39).

## Struktur satu kasus

```
cases/<id>/
  case.json                    label beku + tugas lanjutan + cara menilai
  transcripts/<n>.dialogue.json  sumber dialog ringkas (diedit manusia)
  transcripts/<n>.jsonl          transkrip format Claude Code 2.1.335, dibuat dari dialog
  repo/                        keadaan awal repo yang diberikan ke agent
  checks/                      tes tersembunyi (hanya kasus `code`), di-mount baca saja setelah agent selesai, di luar folder kerja agent; `command` menyebut foldernya sebagai `{checks}` (D55)
```

`case.json`:

| Field | Isi |
|-------|-----|
| `id`, `version`, `frozen` | `id` = nama folder. Label tidak diubah setelah `frozen`; koreksi = versi baru (13 §1) |
| `kind` | `code` (tes otomatis) atau `rubric` (judge menilai dokumen) |
| `origin` | Asal kasus, tanpa nama orang/klien |
| `transcripts` | Path transkrip `.jsonl` |
| `important_facts` | `{id, weight: high\|medium\|low, text}` |
| `distractors` | `{id, text}`: hal yang tidak layak dicatat, termasuk usulan yang kemudian dibatalkan |
| `followup_task` | Prompt untuk agent di sesi berikutnya. Tidak menyebut faktanya |
| `success_check` | `tests`: `command` + `fact_map` (prefiks nama tes → fakta). `rubric`: `output_file`, `pass_score`, `criteria` `{id, fact, weight, text}` |

Aturan menyusun tes tersembunyi (dari pilot):
- Satu tes per fakta, prefiks `test_f<N>`, dan tiap tes harus bisa lulus **terlepas dari fakta lain**. Contoh: tes F2–F5 di `metric-glossary` membaca peta definisi dari bentuk response apa pun, dan hanya F1 yang memeriksa bentuknya.
- Repo awal harus gagal di semua tes tersembunyi.
- Ambil fungsi yang diuji **di luar** `assertRaises`. Kalau tidak, repo awal yang belum punya fungsinya ikut "lulus" karena `AttributeError`.
- Fakta yang mempertahankan perilaku lama (mis. "tool_result tetap diambil") diuji bersama perubahan yang bisa merusaknya, supaya repo awal tetap gagal.

## Membuat transkrip

```
scripts/eval/mk_transcript.py fixtures/eval/cases/*/transcripts/*.dialogue.json
```

Hasilnya deterministik. Transkrip dibaca harness lewat adapter produk (`aimem-adapters::claude_code`).

## Menjalankan

```
cargo run -p aimem-eval -- validate
cargo run -p aimem-eval -- run --agent claude|codex --condition off|oracle [--case ID]
cargo run -p aimem-eval -- extract --base-url ... --api-key-file ... --model ... --price-in ... --price-out ...
```

`run` menjalankan agent (kuota langganan) dan `extract` memanggil API berbayar, jadi **minta persetujuan dulu** (AGENTS.md). Keduanya butuh Linux dengan `bwrap` (bubblewrap): setiap agent, tes tersembunyi, dan judge berjalan di sandbox tanpa akses ke home pengguna, dengan salinan login tanpa refresh token (D55). Bila token akses Claude Code atau Codex tidak bertahan sampai run selesai, batch berhenti; pakai agent itu sekali supaya loginnya diperbarui, lalu ulangi. Hasil ditulis di luar repo, ke `$AIMEM_EVAL_DIR`; bawaannya `$XDG_DATA_HOME/aimem/internal/eval`.

Kondisi `oracle` menyuntikkan semua `important_facts` lewat hook `SessionStart` sebagai blok `<aimem-memory>`. Ini batas atas manfaat memory: kalau `oracle` tidak membantu, kasusnya perlu diganti.
