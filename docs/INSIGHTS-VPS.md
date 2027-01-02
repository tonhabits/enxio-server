# INSIGHTS-VPS — riset domain nyata (Exodus Router & Engineered VPS)

Catatan riset pemakaian nyata, kompetitor, dan standar resmi (arahan owner 2027-01-01
15:38 UTC). Setiap entri mencantumkan kelas bukti: **FAKTA** (sumber tertaut), **HIPOTESIS**
(interpretasi), **KEPUTUSAN** (implikasi produk).

## 2027-01-01 — Sinyal pasar: inventory VPS terfragmentasi

**FAKTA (sumber publik, diakses 2027-01-01):**
- `rostr` — "lightweight, CLI-first server inventory system that uses YAML" (MIT, 2026):
  https://github.com/wnstify/rostr
- `sigma` — "lightweight VPS fleet management platform … track instances across dozens of
  small cloud providers, manage IP addresses with carrier labels" (2026):
  https://github.com/lai3d/sigma
- `opspulse` — "Infrastructure Action Runner — lightweight, single-binary CLI for self-hosted
  server management" (Apache-2.0, 2026): https://github.com/volcano6/opspulse
- `server-inventory` — menekankan inventory berjalan "entirely on infrastructure you control"
  karena tool SaaS berbayar meminta kredensial dan topologi dikirim ke pihak ketiga:
  https://github.com/rushikeshsakharleofficial/server-inventory
- `infra-node` — mengelola host, grup, template config, vault entries, container/VM via UI
  dengan canonical state di SQLite: https://github.com/Sancaaa/infra-node

**HIPOTESIS:** permintaan nyata ada pada (1) inventaris YAML/JSON milik sendiri tanpa SaaS,
(2) pengelolaan banyak provider kecil, (3) single-binary ringan, (4) kredensial tetap lokal.
Tool yang ada fokus pada inventory/UI; belum banyak yang menjadikan *consent* dan *hash
deterministik* sebagai kontrak utama.

**KEPUTUSAN:** ENXIO-SERVER mempertahankan manifes JSON deterministik + `vault:` reference,
menambah diff/attestation (sudah ada), dan memprioritaskan desktop app + version manager agar
pengguna non-CLI bisa memakai tanpa menyerahkan kredensial ke SaaS.

## 2027-01-01 — Sinyal operasional: config drift & visibilitas

**FAKTA (sumber publik, diakses 2027-01-01):**
- Kaltimedia (Agu 2026) menyebut keluhan umum VPS: provisioning lambat, *config drift*,
  visibilitas lemah, perencanaan resource goyah: https://kaltimedia.com/2026/08/22/common-vps-management-challenges-and-how-to-overcome-them/
- HostMyCode (2026): "most VPS outages aren't dramatic—they're slow drift": log membesar,
  backup tidak jalan, konfigurasi bergeser: https://www.facebook.com/HostMyCode/posts/1593442986119862/
- Liquid Web VPS Trends: keluhan pengguna shared hosting: harga (40%) dan kontrol/konfigurasi
  terbatas (38%): https://www.liquidweb.com/white-papers/vps-trends-report/

**HIPOTESIS:** drift terdeteksi jika ada *desired state* yang bisa di-hash dan di-diff. Nilai
jual utama bukan "remote shell otomatis", melainkan bukti perubahan yang bisa diaudit.

**KEPUTUSAN:** `enxio spec diff` (v0.2.0) dan `spec quota` (v0.3.0) adalah fitur inti, bukan
pelengkap; tampilkan diff/hash di desktop app dan launcher. `router attestation` memberi sidik
jari armada untuk membandingkan state antar waktu.

## 2027-01-01 — Sinyal standar: deklaratif vs imperatif (Terraform/Ansible)

**FAKTA (sumber publik, diakses 2027-01-01):**
- Terraform: provisioning deklaratif + state tracking; Ansible: konfigurasi prosedural per
  modul; banyak tim memakai keduanya: https://coddy.tech/vs/terraform-vs-ansible
- Panduan 2026: model deklaratif mendefinisikan desired state dan menyerahkan langkah ke tool,
  memberi idempotensi & koreksi drift: https://khimananda.com/blog/declarative-vs-imperative-infrastructure
- HashiCorp: Terraform + Ansible saling melengkapi: https://www.hashicorp.com/fr/blog/terraform-ansible-unifying-infrastructure-provisioning-configuration-management

**HIPOTESIS:** pengguna terbiasa dengan "desired state + plan/diff"; CLI yang mencetak diff
deterministik + hash terasa familier dan dapat dipercaya. Engineered VPS sebagai *spec* adalah
analog "plan" tanpa state backend berat.

**KEPUTUSAN:** pertahankan model spec deklaratif + `diff_hash`/`fleet_hash`; tambahkan
validasi konflik port/OS dan export trace agar bisa dipakai di alur review/PR.

## 2027-01-01 — Sinyal UX: desktop & version manager

**FAKTA (arahan owner 15:38 UTC):** rilis desktop harus dobel-klik jalan tanpa jendela konsol,
punya ikon, version manager (pilih/switch/reinstall; data aman), dan dokumentasi visual di
README.

**KEPUTUSAN:** v0.4.x: GUI native ringan (X11 di Linux, Win32 di Windows), `.desktop` entry +
ikon, `enxio vm` version manager dengan data user di `~/.enxio/data/` yang tidak disentuh
operasi versi. App tetap bisa `--once`/`--version` untuk CI/smoke.

## 2027-01-02 — Riset lanjutan: hash drift, provenance, dry-run, higiene rahasia

**FAKTA (sumber publik, diakses 2027-01-02):**
- `hosthalla` (Go, 2026) — dashboard self-hosted untuk host/tag/SSH access + agent heartbeat;
  README memperingatkan ekspor JSON dapat memuat rahasia terdekripsi ("Treat exported JSON
  files as sensitive"): https://github.com/yazmeyaa/hosthalla
- `rostr` (2026) — YAML sebagai single source of truth, `rostr --dry-run add ...` untuk
  preview perubahan, `rostr audit-os --fix`, log operasi: https://github.com/wnstify/rostr
- `RackPeek` (2026) — CLI + web app inventaris homelab dalam YAML portabel:
  https://github.com/Timmoth/RackPeek
- `CoLiPas` (2026) — console operasi self-hosted; riwayat resource hanya mencatat metrik
  setelah koleksi sukses dan **melabeli sumber nyata vs simulasi** ("labels real and
  simulated sources"): https://github.com/nmklio/CoLiPas
- `starry` (2026) — GitOps single-binary; rekonsiliasi drift memakai `ImageId` dan
  `starry.spec.hash`: https://github.com/perdub/starry
- `kuby` (2026) — spec deklaratif dengan label `kuby.resource.spec.hash` untuk deteksi drift:
  https://github.com/mindmain/kuby
- `vz` — "`vz diff` is the product surface": diff fleet-wide sebagai tampilan utama:
  https://github.com/nponeccop/vz
- `clad` — rollback LIFO otomatis saat task gagal, drift detection, audit log JSONL:
  https://github.com/pepa65/clad
- `forjar` — hash state per resource (BLAKE3) + provenance chain (state lock, syscall trace,
  event log) dan output drift `DRIFTED (content_hash changed: blake3:e5f6... → blake3:x9y8...)`:
  https://github.com/paiml/forjar/blob/main/docs/specifications/forjar-spec.md
- `vpscfgfarm` — observasi read-only dipisah dari jalur mutasi terikat kontrak (lock, live
  outage check, backup, sync, build, verify, drift confirmation, unlock):
  https://github.com/afterdarksys/vpscfgfarm

**HIPOTESIS:** standar 2026 bergeser dari "remote shell otomatis" ke **bukti yang bisa
diaudit**: hash per objek (spec hash), diff sebagai permukaan produk, provenance chain, dan
rollback yang bisa diuji. Pengguna juga makin sensitif terhadap rahasia yang bocor lewat
ekspor. Tool yang menonjolkan "real vs simulated" mendapat kepercayaan lebih.

**KEPUTUSAN (untuk siklus berikutnya):**
1. Pertahankan `vault:` reference dan jangan pernah mengekspor rahasia; `router attest`/
   `trace export` hanya berisi hash + metadata (sudah; ditegaskan di docs).
2. Tambahkan **preview/dry-run** pada jalur mutasi: `router reconfigure --dry-run` yang
   mencetak diff + attestation hasil tanpa menulis file (meniru `rostr --dry-run` dan kontrak
   mutasi `vpscfgfarm`).
3. Perkuat **provenance**: setiap aksi mutasi (reconfigure/rollback) dapat dicatat ke proof
   trace (`trace append --kind reconfigure --payload <diff_hash>`) — didokumentasikan sebagai
   alur resmi review.
4. Label **FAKTA vs SIMULASI** dipertahankan di semua output (health, reality, quota);
   jangan pernah mengklaim kapasitas fisik atau probe jaringan.
5. Rollback manifest (v0.8.1) adalah padanan deterministik `clad` LIFO rollback tanpa
   eksekusi remote; self-check re-apply wajib dipertahankan.

## Sinyal yang dipantau berikutnya

- Adopsi nyata version manager (berapa versi terpasang; apakah reinstall dipakai).
- Keluhan GUI/aksesibilitas dari pengguna; kebutuhan tema terang/gelap.
- Standar keamanan SSH/vault (format referensi kredensial) dan ekspektasi audit log.
- Permintaan format manifes (YAML vs JSON) — saat ini JSON ketat integer-only demi determinisme;
  `rostr`/`RackPeek` menunjukkan YAML populer, tetapi YAML rapuh untuk determinisme hash.
- Adopsi dry-run/preview pada alur mutasi (v0.8.3) dan pencatatan provenance ke proof trace.
- Ekspektasi audit log JSONL (clad/forjar) vs proof trace hash-chain milik ENXIO.
