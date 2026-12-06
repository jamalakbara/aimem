# 03 — Model data (kontrak)

> Status: v0.2, disetujui 2026-12-05 (D49). Dokumen ini adalah kontrak. Jangan menambah tipe, status, atau field tanpa mengubah dokumen ini di PR yang sama.

## 1. Entitas

| Entitas | Tujuan |
|---------|--------|
| `workspace` | Unit memory dan batas isolasi tenant |
| `member` | Pengguna dalam workspace, dengan peran |
| `device` | Perangkat terdaftar, memegang token bercakupan workspace |
| `session` | Satu sesi agent; menunjuk transkrip (pointer, bukan salinan) |
| `record` | Catatan memory hasil olahan |
| `evidence` | Kutipan sumber untuk sebuah record |
| `claim` | Lease atas tugas |
| `ingest_item` | Potongan transkrip/sumber yang menunggu atau selesai diekstrak |
| `audit_event` | Jejak tindakan (baca/tulis/hapus/ekspor/ubah trust) |
| `rejection` | Sidik jari isi record yang ditolak manusia, agar tidak diekstrak ulang |
| `proposal` | Usulan perubahan (dari agent atau sistem) yang menunggu keputusan manusia |

## 2. Record

| Field | Tipe | Keterangan |
|-------|------|------------|
| `id` | ULID | |
| `workspace_id` | ref | Wajib; dipaksa oleh row-level security (10) |
| `type` | enum | `decision` \| `fact` \| `attempt` \| `incident` \| `preference` \| `handoff` \| `overview` |
| `title` | text | ≤ 120 karakter |
| `body` | text | Ringkas (pedoman ≤ 300 kata). Bahasa mengikuti percakapan sumber |
| `lang` | text | Kode bahasa isi |
| `status` | enum | `active` \| `superseded` \| `archived` \| `rejected` \| `proposed` |
| `supersedes` | ref? | Record yang digantikan |
| `superseded_by` | ref? | Terisi bila `status=superseded` |
| `trust` | enum | `verified` \| `auto` \| `unverified` |
| `confidence` | float 0–1 | Dari ekstraktor; kosong untuk `manual` atau keluaran pilot v0 yang belum memberi skor (D62) |
| `scope` | enum | `workspace` \| `personal` \| `private` — aturan lengkap di §2.4 |
| `content_fingerprint` | text | Hash isi ternormalisasi (judul + badan); dasar dedupe cepat dan tabel `rejection` (§10) |
| `source_kind` | enum | `session` \| `import` \| `manual` |
| `created_by` | ref + agent | Pengguna dan agent/provenance (mis. `claude-code`, `codex`, `web`) |
| `paths` | text[]? | Opsional; file/folder terkait (proyek kode) |
| `commit_sha` | text? | Opsional; commit saat dicatat (proyek kode) |
| `tags` | text[] | Bebas, huruf kecil |
| `ttl_class` | enum | Kelas peluruhan: `short` \| `medium` \| `long` \| `none` (12) |
| `stale` | enum | `no` \| `maybe` \| `yes` |
| `last_validated_at` | timestamp? | |
| `extractor_version` | text? | Untuk ekstraksi ulang |
| `version` | int | Penguncian optimistik |
| `created_at`, `updated_at` | timestamp | |

### 2.1 Tipe record
| Tipe | Isi | Pedoman |
|------|-----|---------|
| `decision` | Pilihan beserta alasan dan alternatif yang ditolak | Selalu sertakan *kenapa* |
| `fact` | Fakta/gotcha/batasan yang tidak jelas dari sumber lain | Hanya yang tidak bisa dibaca langsung dari kode |
| `attempt` | Pendekatan yang dicoba dan hasilnya (terutama gagal) | Sertakan penyebab gagal |
| `incident` | Masalah (produksi atau proses) dan penyebabnya | |
| `preference` | Preferensi/aturan kerja dari pengguna | Hasil ekstraksi otomatis berscope `workspace`/`private`; menjadi `personal` hanya lewat promosi pengguna (§2.4, D47) |
| `handoff` | Status kerja: selesai, belum, berikutnya, kendala | Meluruh cepat |
| `overview` | Ringkasan arsitektur/modul/tujuan proyek | Diperbarui, bukan ditambah terus |

### 2.2 Status dan transisi
```
 (kandidat) ──► active ──► superseded   (punya pengganti)
                  │  └───► archived     (disimpan, tidak dipakai)
                  └──────► rejected     (ditolak manusia; tidak disuntikkan; mencegah ekstraksi ulang yang sama)
```
- `proposed`: record usulan (mis. dari `aimem_correct` oleh agent) yang **tidak disuntikkan** dan tidak mengubah record target sampai manusia menerima proposal-nya (§11). Saat diterima: record target → `superseded`, record usulan → `active`, dalam satu transaksi.
- Tidak ada penghapusan lunak lewat status. Penghapusan sungguhan hanya lewat API hapus (10 §6).
- Mengubah `body` record `verified` membuat versi baru; versi lama tetap bisa ditelusuri.

### 2.3 Trust
| Trust | Asal | Perlakuan injeksi |
|-------|------|-------------------|
| `verified` | Dikonfirmasi/ditulis manusia | Diprioritaskan |
| `auto` | Ekstraksi dengan keyakinan ≥ ambang (usulan 0.7) **dan ≥ 1 evidence `origin=user`** (§3) | Normal |
| `unverified` | Keyakinan rendah, impor belum direview, **atau buktinya hanya `origin=agent`/`tool`** | Disuntikkan hanya bila relevan sekali, diberi label |

Alasan aturan asal bukti: teks agent dan keluaran tool dapat berasal dari konten tak tepercaya (halaman web, isi file, issue) sehingga tidak boleh langsung menjadi `auto` (10 §4). Record `unverified` tetap disimpan dan dapat dinaikkan satu klik di inbox.

Hanya anggota berizin (09) yang boleh menaikkan trust ke `verified`.

### 2.4 Scope
| Scope | Terlihat oleh | Berlaku di | Aturan |
|-------|---------------|------------|--------|
| `workspace` | Anggota sesuai peran | Workspace itu | Default |
| `private` | Hanya pembuatnya | Workspace itu saja | Evidence ikut privat; tidak ikut ekspor anggota lain |
| `personal` | Hanya pemiliknya | Semua workspace milik pemilik | **Hanya `type=preference`**; badan wajib netral proyek (tanpa nama proyek, path, klien, repo); evidence **terkunci** di workspace asal |

Aturan:
- **Pewarisan:** record dari sesi `visibility=private` otomatis `scope=private`. Scope record tidak boleh lebih longgar daripada sesi sumbernya.
- **Tidak ada "personal tapi dibagikan".** Bila perlu dibagikan, jadikan `workspace`.
- Saat `personal` disuntikkan ke workspace lain, hanya judul dan badan yang tampil; evidence tidak.
- Ekstraksi otomatis **tidak langsung membuat `personal`**: preferensi hasil ekstraksi dibuat sebagai `workspace` atau `private`. Promosi ke `personal` dilakukan pengguna (inbox) setelah validator netralitas lolos (menolak bila badan memuat nama workspace, path, atau nama repo/klien yang dikenal). Ditetapkan, 16 D47.
- `personal` dan `private` hanya diekspor oleh pemiliknya.

## 3. Evidence
| Field | Keterangan |
|-------|------------|
| `record_id` | |
| `session_id` / `source_ref` | Sesi atau sumber impor |
| `excerpt` | Kutipan singkat, **harus** substring dari sumber (divalidasi saat ekstraksi) |
| `locator` | Offset/turn dalam transkrip atau halaman/baris dalam dokumen |
| `origin` | `user` (turn pengguna) \| `agent` (teks agent) \| `tool` (keluaran tool) \| `import` \| `manual` |
| `echo` | `true` bila turn itu menyusul penyuntikan record yang sama di sesi itu (agent mungkin mengutip suntikan); **tidak dihitung** sebagai bukti baru (04 §5) |
| `captured_at` | |

Evidence disimpan permanen (kecil). Transkrip mentah sementara (07 §5).

## 4. Session
`id`, `workspace_id`, `member_id`, `agent` (`claude-code`\|`codex`\|…), `device_id`, `started_at`, `ended_at`, `transcript_ref` (path + hash di device, atau kunci object store), `retention_expires_at`, `visibility` (`shared`\|`private`; default `shared`; `private` membuat semua record turunan ber-`scope=private`, lihat 2.4), `capture_state` (`open`\|`flushed`\|`extracted`\|`skipped`\|`incognito`).

## 5. Claim
`id`, `workspace_id`, `task_key` (teks bebas atau referensi eksternal), `held_by` (member + agent), `expires_at`, `heartbeat_at`, `released_at?`. Lease berakhir otomatis bila tidak ada heartbeat (09 §4).

## 6. Identitas dan konkurensi
- ID ULID agar terurut waktu dan aman dibuat di klien.
- Pembaruan memakai `version` (optimistic locking); konflik → klien mengambil ulang dan memutuskan. Tidak ada penggabungan teks otomatis; perubahan makna dilakukan lewat supersede.
- **Idempotensi capture memakai hash isi per turn, bukan offset file.** `turn_key = H(session_id ‖ turn_key_sebelumnya ‖ H(isi_turn_ternormalisasi))` (rantai hash). Rantai mencegah dua turn berisi sama (mis. "ok" dua kali) dianggap duplikat, dan membuat hook dan daemon yang membaca turn yang sama menghasilkan kunci yang sama. **`H` = SHA-256** (portabel lintas bahasa). Normalisasi harus deterministik dan dispesifikasikan persis: Unicode NFC, akhir baris `\n`, spasi di ujung dipangkas, tanpa metadata yang berubah-ubah (timestamp, ID internal agent). Spesifikasi ini disertai vektor uji JSON (17 §1.2). Bila transkrip ditulis ulang agent sehingga rantai tidak cocok, bagian itu diperlakukan sebagai turn baru, dan duplikasi isi ditangkap di dedupe record (04 §5).
- Ekstraksi idempoten: kunci `(workspace_id, chunk_hash, extractor_version)`; `chunk_hash` diturunkan dari `turn_key` para turn dalam potongan.

## 7. Ekspor
Ekspor penuh dalam JSON Lines (satu record per baris dengan evidence dan riwayat versi) dan opsi markdown per record. Ekspor adalah fitur wajib, bukan tambahan (14 §6).

## 8. Ingest item
Satu unit pekerjaan ekstraksi/impor. Tidak menyimpan isi percakapan dalam log atau pesan error.

| Field | Keterangan |
|-------|------------|
| `id` | ULID |
| `workspace_id`, `session_id?` | `session_id` kosong untuk impor non-sesi |
| `kind` | `turn` \| `import_chunk` \| `manual` |
| `turn_key` | Kunci idempotensi (§6); kosong untuk `import_chunk` (dipakai `source_ref` + hash) |
| `chunk_hash`, `extractor_version` | Kunci idempotensi ekstraksi |
| `payload_ref` | Penunjuk ke isi tersaring (object store), mengikuti retensi 07 §5 |
| `state` | `pending` \| `extracting` \| `done` \| `failed` \| `skipped` |
| `attempts`, `last_error_code` | Hanya kode galat, tanpa isi |
| `provider_id`, `tokens_in`, `tokens_out` | Untuk biaya per workspace (07 §4) |
| `created_at`, `done_at` | |

## 9. Audit event
Append-only; tidak memuat badan record atau isi percakapan.

| Field | Keterangan |
|-------|------------|
| `id`, `at` | ULID dan waktu |
| `workspace_id` | |
| `actor_type`, `actor_id` | `member` \| `device` \| `system` dan ID-nya |
| `action` | `record.create/update/supersede/verify/reject/delete`, `session.delete`, `workspace.delete`, `export`, `member.add/remove/role`, `token.create/revoke`, `retention.run`, `provider.change`, `consolidation.apply`, `proposal.create/accept/reject` |
| `target_type`, `target_id` | Sasaran tindakan |
| `outcome` | `ok` \| `denied` \| `error` |
| `detail` | JSON kecil tanpa isi (mis. trust lama→baru, jumlah baris) |

## 10. Rejection
Mencegah hal yang ditolak manusia diekstrak ulang (12 §5).

| Field | Keterangan |
|-------|------------|
| `id`, `workspace_id` | |
| `content_fingerprint` | Hash isi ternormalisasi |
| `embedding` | Opsional, untuk mencocokkan isi yang sangat mirip (ambang usulan, disetel di eval) |
| `record_id?` | Record asal (dapat kosong setelah dihapus) |
| `rejected_by`, `rejected_at` | |

Entri `rejection` ikut dihapus bersama record atau workspace asalnya (10 §6).

## 11. Proposal
Usulan perubahan yang menunggu keputusan manusia. Dipakai untuk tulis dari agent via MCP (04 §6), promosi ke `personal` (§2.4), dan usulan konsolidasi (12 §4).

| Field | Keterangan |
|-------|------------|
| `id`, `workspace_id` | |
| `kind` | `supersede` \| `archive` \| `promote_personal` \| `consolidate` |
| `target_record_id` | Record yang akan diubah |
| `payload_record_id?` | Record usulan (status `proposed`) untuk `supersede`/`consolidate` |
| `proposed_by` | Anggota + agent + `session_id` |
| `reason` | Alasan singkat dari pengusul (tanpa isi sensitif) |
| `status` | `open` \| `accepted` \| `rejected` \| `expired` |
| `decided_by`, `decided_at` | |

Aturan: hanya anggota berizin yang menerima; penerimaan menjalankan perubahan dalam satu transaksi dan menulis audit; proposal `open` kedaluwarsa otomatis (usulan 30 hari); proposal dihapus bersama record/workspace asalnya.

## 12. Session event
Unit ternormalisasi yang dibaca adapter dari transkrip atau masukan hook (06 §2), lalu dipakai capture (04). **Tidak disimpan sebagai entitas**: isinya masuk spool dan tunduk pada penyaringan 04 §2. Tipe Rust: `aimem_schema::SessionEvent`.

| Field | Tipe | Keterangan |
|-------|------|------------|
| `session_id` | text | ID sesi dari agent |
| `agent` | enum | `claude-code` \| `codex` (sama dengan `session.agent`, §4) |
| `ts?` | text | Waktu dari agent (RFC 3339), bila ada |
| `role` | enum | `user` \| `assistant` \| `tool` \| `system`. `user` hanya untuk teks yang ditulis manusia; teks buatan alat agent (catatan meta, ringkasan compaction) tidak pernah menjadi `user` (D20, D52) |
| `text` | text | Isi apa adanya (belum disaring). Kosong untuk pemanggilan tool |
| `tool?` | objek | Hanya untuk `role = tool`, lihat di bawah |
| `locator` | objek | `byte_offset?` (awal baris sumber di file; **kosong** untuk event yang hanya berasal dari masukan hook, tidak pernah dikarang), `block` (indeks blok dalam baris), `entry_id?` (ID entri dari agent). Dipakai `evidence.locator` (§3) |

`tool`: `name?` (ada pada pemanggilan; kosong pada hasil), `call_id?` (ID dari agent yang memasangkan pemanggilan dengan hasilnya), `args_summary?` (argumen JSON ringkas: tiap string ≤ 60 karakter, total ≤ 200 karakter, keduanya **termasuk** elipsis `…`, kunci terurut), `error` (hasil melaporkan galat; tidak diserialisasi bila `false`).

Pemanggilan dan hasil tool adalah **dua event terpisah** yang dipasangkan lewat `call_id`, karena keduanya bisa jatuh di delta berbeda (D52).

## 13. Spool capture lokal (M1, D61)

Spool dipartisi per sesi. Setiap segmen JSONL bernomor memuat satu baris checkpoint, diikuti nol atau lebih baris event. Checkpoint berisi `cursor` adapter (`offset`, `discarding`, `file_id` opsional dengan `dev` dan `ino`, serta `tail_hash`) dan `turn_key` terakhir sebagai larik 32 byte. Baris event berisi `turn_key` (hex kecil) dan `event` (`SessionEvent`, §12), setelah penyaringan. Untuk pemanggilan tool capture, `tool.args_summary` berisi objek JSON ringkas dengan opsi numerik/boolean dan, sesuai level, path dari argumen yang diizinkan (D63). Teks hasil tool dipindai sebelum dipotong. Segmen tanpa event dapat memajukan kursor melewati baris yang diabaikan.

Untuk capture awal, unit rantai §6 adalah satu `SessionEvent` yang lolos penyaringan. Isi yang di-hash adalah UTF-8 JSON ringkas dari larik `[role, text, tool_signature]`. `tool_signature` bernilai `null` atau larik `[name, error]` dengan nama opsional. Teks memakai NFC, LF dan pangkas spasi di ujung setiap baris. Timestamp, locator, argumen, dan ID internal agent dikecualikan dari hash. Kunci dihitung dari byte UTF-8 ID sesi, 32 byte kunci sebelumnya (nol pada awal atau reset), dan 32 byte SHA-256 isi. ID tool dan entri yang lolos penyaringan tetap dipakai sebagai locator, sedangkan ID yang akan berubah karena penyaringan diganti dengan digest SHA-256 yang deterministik agar pasangan tool tetap bisa dicocokkan.


## 14. Ekstraksi lokal awal (M1, D62)

SQLite menyimpan record dan evidence bersama dalam payload JSON dengan indeks unik `(workspace_id, content_fingerprint)`. Dedupe awal mempertahankan catatan pertama dengan judul dan badan ternormalisasi yang sama. Tabel internal `consumed_turn` menyimpan kunci unik `(workspace_id, extractor_version, turn_key)`. Tabel internal `extraction_chunk` menyimpan kunci `(workspace_id, extractor_version, chunk_hash)` dan token masukan/keluaran. Ketiganya ditulis dalam satu transaksi singkat setelah respons provider. Tabel lokal `extraction_attempt` mencatat workspace, versi, hash potongan, serta token masukan dan keluaran setiap respons yang melaporkan penggunaan, termasuk JSON yang ditolak. Waktu evidence pada irisan ini adalah waktu ingest. Segmen spool tetap tersedia setelah diproses.

Keluaran prompt pilot v0 diadaptasi ke tipe record 03, yaitu `constraint → fact` dan `convention → preference`. Bukti harus menunjuk ke tepat satu event sumber. V0 belum mengeluarkan skor keyakinan, sehingga record berstatus `active` dan trust `unverified`. Metadata lokal memakai anggota `local`, bahasa `und`, scope `workspace`, dan `ttl_class=none`. Tidak ada inferensi visibilitas pribadi dari teks sumber.


## 15. Penanda briefing lokal (M1, D64)

`capture/<session-id>/briefing.json` adalah penanda sesi lokal di luar segmen JSONL. Isinya objek dengan field `injected`, larik ULID record yang disiapkan untuk dikirim dalam satu briefing. Tidak menyimpan judul, isi, atau bukti. Publikasi atomik dilakukan di bawah lock sesi sebelum hook menulis konteks. Jika proses berhenti antara publikasi dan penulisan konteks, hook berikutnya melewati briefing untuk sesi tersebut.


D65 menambah `workspace_id` dan `boundary` opsional pada penanda briefing. Jika file transkrip tersedia, `boundary` memuat `offset` (panjang file sebelum injeksi), `dev`, dan `ino`. Jika transkrip belum ada saat `SessionStart` dengan `source=startup`, batas sementara memakai `offset=0` dan `pending_file=true`. Capture pertama mengikat batas itu ke identitas file sebelum menerbitkan segmen. Penanda lama atau tanpa identitas yang cocok tidak digunakan untuk menolak bukti.

D67 menambah `capture/<session-id>/prompt-injections.json`, sebuah larik hingga 24 penanda dengan bentuk yang sama dengan `briefing.json`. Setiap penanda memiliki batasnya sendiri. Hook memperbaruinya secara atomik di bawah lock sesi dan hanya mencatat ref record yang akan dikirim. SQLite menyimpan indeks turunan `memory_fts` dengan ID, judul, dan isi record workspace. Indeks diperbarui bersama penyimpanan record.
