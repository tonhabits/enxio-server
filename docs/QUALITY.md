# QUALITY — ENXIO-SERVER

Checklist kualitas pengalaman inti (arahan owner 2027-01-01 15:38 UTC). Setiap siklus
menutup **≥1 item secara material** dengan bukti (tes, screenshot, aset rilis). Status
diperbarui tiap rilis.

Legenda: **DONE** (ada bukti terverifikasi) · **PARTIAL** · **OPEN**.

| ID | Item kualitas | Status | Bukti / langkah berikutnya |
| --- | --- | --- | --- |
| Q1 | Output deterministik lintas run/TZ/locale (hash SHA-256 stabil) | DONE | `scripts/verify.sh` diff berulang; verifikator HOME-16 lintas TZ; `selfcheck`, `spec show/diff/quota`, `router`, daemon heartbeat |
| Q2 | Pesan error jelas + exit code konsisten (0 ok, 1 validasi, 2 usage) | DONE | tes unit CLI; verifikator rc=1/2 untuk spec invalid, arg kurang, file hilang |
| Q3 | Proof trace & audit terlihat user | DONE | `enxio trace verify`, `daemon status`, `enxio-app` menampilkan audit head |
| Q4 | Keamanan opt-in & default-deny ditegakkan + teruji | DONE | tes `opt_in=false` ditolak, `vault:` ref wajib, allowlist capsule default-deny, wildcard `*` ditolak |
| Q5 | Onboarding: quickstart, examples, visual tour README | DONE | README Visual tour (GIF/SVG/screenshot/WebM+MP4), 7 examples, docs lengkap |
| Q6 | App desktop sejati: dobel-klik jalan, tanpa jendela konsol, error jelas di log/dialog | DONE | v0.4.0: GUI native Linux X11 + Windows Win32, `#![windows_subsystem = "windows"]`, log `~/.enxio/logs/enxio-app.log`, dialog error Windows, `.desktop` (`Terminal=false`) + `install-desktop.sh`; smoke `xvfb-run` + Windows CI (`gui window created`) |
| Q7 | Version manager/launcher: pilih, switch, reinstall versi; data user aman | DONE | v0.5.0: `enxio vm list/install/use/reinstall/remove/current/data` + bin `enxio-launcher` (`launch app|cli|daemon`), store `~/.enxio/versions/`, data `~/.enxio/data/` tidak disentuh (tes + verify + smoke arsip); remove versi aktif ditolak |
| Q8 | Ikon aplikasi menarik: jendela + `.ico`/`.png`, dipakai di app/README/arsip | DONE | v0.4.0: `assets/icons/enxio.ico` + 5 ukuran PNG, embed RGBA/DIB ke binary, `_NET_WM_ICON` (X11), `WM_SETICON` (Win32), tampil di README, ikut arsip + checksum |
| Q9 | Aksesibilitas: kontras tinggi, keyboard penuh, target sentuh besar, tanpa motion wajib | DONE | v0.4.0 keyboard `R`/`Q`/`Esc` + palet kontras tinggi; v0.6.1: tema gelap/terang (`T`), skala teks small/normal/large (`+`/`-`), navigasi view `Tab` (overview/help), prefs tersimpan `~/.enxio/ui.json`, flag `--theme/--font-scale/--page`, smoke light+large+help di Xvfb |
| Q10 | Aplikasi ringan & cepat (tanpa dependensi eksternal rapuh) | DONE | 0 crate eksternal; binary rilis ~0.4–0.6 MB; perintah < 50 ms |
| Q11 | Offline / tanpa jaringan & tanpa telemetri | DONE | 0 `std::net`; verifikator grep jaringan/exec/unsafe = 0 (sebelum GUI) |
| Q12 | Higiene rilis: arsip Linux+Windows, checksum, smoke arsip, release notes bukti | DONE | release workflow + `scripts/smoke-release.sh`; verifikator harness 11/11 PASS |
| Q13 | Cross-platform CI (Linux/Windows/macOS) | DONE | GitHub Actions matrix hijau tiap PR; release assets 2 OS |
| Q14 | Dokumentasi visual: animasi + screenshot + klip | DONE | `docs/assets/` (GIF 91 KB, SVG, 2 PNG, WebM+MP4); OPE-07 CLOSED |
| Q15 | Riset domain nyata (pemakaian/kompetitor/standar) → keputusan fitur | DONE (berkala) | `docs/INSIGHTS-VPS.md`; diperbarui tiap siklus |
| Q16 | Arsip rilis byte-identik antar OS (tanpa CRLF) + checksum Windows terverifikasi | DONE | `.gitattributes` `* text=auto eol=lf` + binary markers; smoke Windows memverifikasi tiap entri `SHA256SUMS.txt` via `Get-FileHash` (v0.3.2) |
| Q17 | Pesan error menyebut field/konteks + tindakan perbaikan | DONE | v0.4.x field/konteks; v0.7.3 semua error validasi core/router/capsule berakhiran `(hint: ...)` langkah perbaikan konkret; error baca/parse CLI menyebut cek path + JSON integer-only; tes assert hint di setiap error |
| Q18 | `--help`/usage lengkap untuk semua subcommand | DONE | v0.7.3: `enxio <spec|capsule|router|trace|daemon|vm|bench> --help` + `enxio help <cmd>` dengan subcommand, flag, contoh; topik asing exit 2; verify.sh + smoke arsip cek output help |
| Q19 | Kinerja armada besar (100+ spec/node) tetap instan & deterministik | DONE | v0.7.2: `enxio bench [--count N] [--json]` (generator `bench_specs` + `bench_inventory`, 120 spec + 120 node, dua kali run dibandingkan), `scripts/bench.sh` di CI Linux (assert hash sama + `elapsed_ms` ≤ 3000), `verify.sh` + smoke arsip |
| Q20 | Export trace/diff untuk review (mis. JSON) agar bisa ditempel ke PR | DONE | v0.6.0: `spec show/diff/quota --json`; v0.7.0: `enxio trace export [--json]` (JSON kanonik + `export_hash` + `valid`) dan `enxio trace append --kind --payload` (tolak chain tamper, tulis atomik) |
| Q21 | Exodus Router: bukti integritas inventaris (attestation/challenge) yang bisa direkam & diverifikasi offline | DONE | v0.8.0: `enxio router attest <manifest> [--out] [--nonce]` (record kanonik attestation/challenge/response/opt_in_nodes, reality SIMULATION, tanpa probe jaringan) + `enxio router check-attestation <manifest> <record>` (OK/INVALID + hint); tes roundtrip/nonce/tamper/perubahan manifest + verify.sh + smoke arsip |
| Q22 | Exodus Router: plan diff terbaca (before→after + hash) dan rollback manifest deterministik | DONE | v0.8.1: `enxio router diff <from> <to> [--json]` (added/removed/changed per field + `diff_hash`) + `enxio router rollback <from> <to> --out <ops.json>` (ops revert, self-check re-apply = attestation `<from>`, `verified: true`); tes unit + CLI + verify.sh + smoke arsip (diff → rollback → reconfigure → verify) |
| Q23 | Exodus Router: preview mutasi tanpa menulis (dry-run) + alur provenance ke proof trace | DONE | v0.8.3: `enxio router reconfigure --dry-run` (diff + attestation hasil + `diff_hash`, `wrote: false`, tidak pernah menulis file; `--out` opsional/diabaikan) + alur `trace append --kind reconfigure --payload <diff_hash>` → `trace export --json`; tes CLI + verify.sh + smoke arsip |
| Q24 | `enxio-app` dashboard lebih kaya: view fleet (spec, quota, port, node, attestation) | DONE | v0.8.4: view ketiga `fleet` (`Tab` overview→fleet→help), baca `spec.json` + `inventory.json` state dir, tampilkan kapasitas/kuota cap 100 TB/port/spec_hash/fleet_hash/jumlah node per status/attestation/daftar node + label `SIMULATION`; `--page fleet` untuk GUI & `--once`; tes unit + verify.sh + smoke arsip (`--once --page fleet`, `--gui --page fleet` di Xvfb) |
| Q25 | Navigasi keyboard langsung di GUI (lompat ke view tertentu tanpa siklus) | DONE | v0.9.0: `O` overview, `F` fleet, `H` help di X11 + Win32 (selain `Tab`), helper `page_for_key` + tes unit, help view & footer menyebut shortcut, APP_USAGE/README diperbarui |
| Q26 | Status bar/footer dinamis di GUI: status daemon + verifikasi trace terkini | DONE | v0.10.0: `status_line(state_dir)` (`daemon=ok tick=N`, `trace=OK(n)`/`INVALID`/`PARSE_ERROR`/`none`, field disanitasi ASCII) + `footer_line(status)` digambar di X11 & Win32 tiap redraw/auto-refresh; tes unit (absent, live, tamper) |
| Q27 | Provenance bawaan untuk mutasi: reconfigure/rollback/merge/split mencatat `diff_hash` ke proof trace | DONE | v0.11.0: flag `--trace <file>` pada `router reconfigure` (kind `reconfigure`) dan `router rollback` (kind `rollback`); v0.11.1: juga `router merge` (kind `merge`) dan `router split` (kind `split`); chain lama diverifikasi dulu (tamper → rc=1, tidak menulis output), tulis atomik, `--dry-run` tidak menulis trace, `--trace` tanpa nilai rc=2; tes CLI + verify.sh + smoke arsip |
| Q28 | Laporan audit armada deterministik lintas dua visi (spec + inventory + attestation + trace) | DONE | v0.12.0: `enxio audit <spec> <inventory> [--trace <file>] [--json]` — spec_hash/fleet_hash, kuota cap 100 TB, jumlah node per status, opt-in, attestation, trace valid/records/head, `audit_hash` SHA-256, `reality=SIMULATION`; exit 1 untuk spec/inventory/trace invalid; tes CLI + verify.sh + smoke arsip |
| Q29 | Audit satu perintah dari state dir (`spec.json` + `inventory.json` + `daemon.trace`) | DONE | v0.13.0: `enxio audit --state-dir <dir> [--trace <file>] [--json]` — auto-baca `daemon.trace` bila ada, JSON byte-identik dengan bentuk path eksplisit (audit_hash sama), campur posisi+state-dir ditolak rc=2, dir/file hilang rc=1 dengan hint; tes CLI + verify.sh + smoke arsip |
| Q30 | View audit di `enxio-app` dengan `audit_hash` identik CLI | DONE | v0.13.2 (OPE-23 fixed: tombol `A` di X11+Win32 lewat helper teruji `page_for_keysym`/`page_for_vk`); v0.13.1: view keempat `audit` (`--page audit`, tombol `A`, `Tab` overview→fleet→audit→help, `--once --page audit`) — spec/fleet hash penuh, kuota, inventory + opt_in, attestation, trace OK/absent/INVALID, `audit_hash` dari `enxio_daemon::audit_body` yang sama dengan `enxio audit --state-dir`; input invalid → baris `invalid`/`unavailable`; tes unit `audit_view_matches_cli_hash` + verify.sh bandingkan hash app vs CLI + smoke arsip (`--once` & `--gui --page audit`) |
| Q31 | Rencana provisioning deterministik Engineered VPS (`enxio spec plan`) | DONE | v0.15.0: `enxio spec plan <file> [--json]` — langkah terurut allocate-disk/ram/vram/nvme (kuota virtual cap 100000 GB), os-profile, port ingress/egress, claim-class; semua `executed=false`; `spec_hash` + `plan_hash` SHA-256 body kanonik; output human `PROVISION PLAN` + `reality: SIMULATION`; spec invalid atau file hilang/tak terbaca rc=1 dengan hint, argumen hilang rc=2 (koreksi OPE-24 di v0.15.1); tes core `provision_plan_is_deterministic` + CLI `spec_plan_cli` + verify.sh + smoke arsip |
| Q32 | Rencana koneksi Exodus Router kanonik JSON dengan `plan_hash` (`enxio router plan --json`) | DONE | v0.16.0: `enxio router plan <manifest> [--json]` — steps connect (`executed=false`, `auth_ref` vault), health entries, attestation, `claim_class=SIMULATION`, `plan_hash` SHA-256 body kanonik; output human tak berubah; tes router `plan_json_is_deterministic` + CLI `router_plan_json_cli` + verify.sh (determinisme, beda inventory beda hash) + smoke arsip |
| Q33 | Inventaris handle `vault:` lintas manifest tanpa menyentuh secret (LTC credential hygiene) | DONE | v0.18.0: `enxio vault refs <file>... [--json]` — scan rekursif string `vault:<name>`, daftar unik terurut + jumlah pakai + `refs_hash` SHA-256 body kanonik; handle malformed → rc=1 tanpa menggemakan nilai; nilai non-vault tidak pernah dicetak; tes CLI `vault_refs_cli` + verify.sh (termasuk cek tidak ada bocoran nilai) + smoke arsip |
| Q34 | Verifikasi capsule hasil materialize (fingerprint, default-deny, audit chain) | DONE | v0.19.0: `enxio capsule verify <capsule-dir> [--json]` — cek policy.json vs fingerprint dihitung ulang, isolation class, `network_default=deny`, work dir, audit.trace valid + record materialize untuk fingerprint; output `CAPSULE VERIFY` + `capsule_hash` SHA-256 body kanonik; policy/trace tamper atau dir hilang rc=1, argumen hilang rc=2; tes unit capsule + CLI `capsule_verify_cli` + verify.sh + smoke arsip |
| Q35 | Antarmuka connector + simulasi mock offline deterministik (`router simulate`) | DONE | v0.20.0: trait `Connector` + `MockLoopbackConnector` di `enxio-router` (outcome `would-connect`/`skipped-retired`/`skipped-no-consent`/`blocked-no-vault-ref`, `executed=false`, `reality=SIMULATION`, tanpa aktivitas jaringan, nilai non-vault tidak digemakan); CLI `enxio router simulate <manifest> [--json]` + `simulation_hash` SHA-256 body kanonik; tes router `mock_connector_simulation_is_deterministic` + CLI `router_simulate_cli` + verify.sh + smoke arsip |
| Q36 | Format vault file (0600) + resolusi referensi + redaksi (`vault init/check`) | DONE | v0.22.0: `enxio vault init <vault.json>` buat vault kosong mode 0600 (tolak overwrite); `enxio vault check <vault.json> <manifest>... [--json]` cek semua handle `vault:` ada & non-kosong, izin 0600 di Unix (terlalu terbuka → rc=1 hint chmod 600), laporan required/present/missing/unused + `check_hash`; nilai secret tidak pernah dicetak/di-hash/digemakan; tes CLI `vault_init_and_check_cli` + verify.sh (cek tidak ada bocoran nilai) + smoke arsip |
| Q37 | Diagnosa kesehatan state dir satu perintah (`enxio doctor`) | DONE | v0.24.0: `enxio doctor [--state-dir <dir>] [--json]` — cek read-only heartbeat, spec.json, inventory.json, daemon.trace, audit_hash; file opsional hilang = warn, file invalid/dir hilang = fail rc=1; ringkasan ok/warn/fail + `doctor_hash` SHA-256 body kanonik; tes CLI `doctor_cli` + verify.sh (state sehat, kosong, tamper, dir hilang, arg hilang) + smoke arsip |
| Q38 | Rencana kebijakan capsule kanonik JSON dengan `policy_hash` (`capsule plan --json`) | DONE | v0.26.0: `enxio capsule plan <file> [--check <host>] [--check-port <port>] [--json]` — allowlist, egress ports, limits, isolation, `network_default=deny`, `claim_class=SIMULATION`, `fingerprint`, `checks` (`allowed`/`target`), `policy_hash` SHA-256 body kanonik (termasuk checks); output human menambah `policy_hash:`; tes unit capsule `plan_json_is_deterministic` + CLI `capsule_plan_json_cli` + verify.sh + smoke arsip |
| Q39 | Validasi fleet manifest sesuai dokumentasi (`spec validate` untuk `specs[]`) + hint jelas untuk subcommand single-spec | DONE | v0.27.0: `enxio spec validate <file>` menerima spec tunggal atau fleet manifest (`specs[]`) — validasi tiap spec, output `SPEC OK`/`specs: N`/`spec: <name> os=.. spec_hash=..`, `--json` `{claim_class,spec_count,specs[],valid}`; `spec show`/`spec plan` pada fleet manifest → rc=1 dengan hint actionable; tes CLI `spec_validate_fleet_cli` + verify.sh + smoke arsip |
| Q40 | Eksekusi perintah di dalam capsule dengan env bersih + audit exec (`capsule run`) | DONE | v0.28.0: `enxio capsule run <capsule-dir> -- <command> [args...]` — verifikasi capsule dulu (tamper → rc=1 tanpa eksekusi), cwd=`work/`, env di-scrub (hanya `PATH` warisan + `HOME`/`TMPDIR`/`TEMP`/`TMP`=`work/` + `ENXIO_CAPSULE`/`ENXIO_CAPSULE_FINGERPRINT`; Windows tetap `SystemRoot`/`ComSpec`/`PATHEXT`/`WINDIR`), catat `exec-start`/`exec-exit` ke audit chain, exit code anak diteruskan, output jujur `network_isolation: none` + `reality: LOCAL EXECUTION`; tes unit capsule + CLI `capsule_run_cli` + verify.sh (sentinel env, exit 3, tamper) + smoke arsip |
| Q41 | Validasi identitas unik armada: nama spec duplikat di fleet manifest ditolak | DONE | v0.29.0: `parse_specs` menolak nama spec duplikat dengan error `fleet manifest has duplicate spec name "x" (hint: give each spec a unique name)` sehingga `spec validate`, `spec quota`, dan `audit` tidak lagi menghitung ganda secara diam-diam (node id duplikat sudah ditolak di router); tes core `parse_specs_single_and_fleet` + verify.sh (validate & quota negatif) |
| Q42 | Isolasi jaringan opt-in untuk eksekusi capsule (`capsule run --net-none`, Linux user+net namespace) dengan capability probe jujur | DONE | v0.31.0: `enxio capsule run <dir> [--net-none] -- <cmd> [args]` — probe `unshare -rn -- true` sebelum eksekusi; tidak tersedia/non-Linux → rc=1 + hint, tanpa record `exec-start`; sukses → perintah dibungkus `unshare -rn --`, audit `exec-start` mencatat `isolation=net=none`, output `network_isolation: linux user+net namespace via unshare -rn (loopback only; other namespaces not isolated)` + `isolation: directory+policy + user+net namespace`, exit code anak diteruskan; default tanpa flag tidak berubah (`network_isolation: none`); tes unit capsule `run_in_capsule_net_none_is_honest` + CLI `capsule_run_net_none_cli` + verify.sh/smoke-release.sh kondisional (probe `unshare -rn`) |
| Q43 | Capability matrix isolasi capsule machine-readable (`capsule capabilities [--json]`) dengan probe nyata + hash | DONE | v0.32.0: `enxio capsule capabilities [--json]` — `os`, `isolation`, `env_scrub: available`, `net_none_available` + `net_none_detail` hasil probe `unshare -rn` nyata (logika probe bersama `net_none_probe` dengan `capsule run --net-none`), `cgroups`/`mount_pid_namespaces`/`windows_job_objects: not implemented` eksplisit, `reality: CAPABILITY PROBE (local machine; no network, no secrets)`, `capabilities_hash` SHA-256 body kanonik; tes unit capsule `capabilities_probe_is_honest_and_deterministic` + CLI `capsule_capabilities_cli` + verify.sh (determinisme JSON, nilai sesuai probe) + smoke arsip |

## Produk utama yang dinilai (dua visi, inti — bukan sekunder)

1. **Engineered VPS (spec engine):** alur penuh author → `spec validate` → `spec show` →
   `spec diff` → `spec quota` → proof trace/hash. User harus bisa menulis spec, melihat
   kesalahan dengan jelas, membandingkan dua state, menghitung kuota armada, dan memverifikasi
   hash tanpa membaca source.
2. **Exodus Router (inventory engine):** alur penuh tulis inventaris opt-in → `router verify`
   → `router plan` → `router merge/split/reconfigure` → `capsule plan/materialize` → audit
   trace. User harus yakin hanya server berizin yang masuk, bisa mengubah armada lewat
   manifes deterministik, dan bisa memeriksa hasilnya.
3. **Pengalaman aplikasi:** CLI `enxio`, daemon `enxio-serverd`, dashboard `enxio-app`
   (menuju desktop GUI native), version manager/launcher, ikon, instalasi dobel-klik.

## Standar pembanding dari riset domain (lihat `docs/INSIGHTS-VPS.md`)

| Pembanding | Yang diambil | Sumber |
| --- | --- | --- |
| Terraform `plan`/`diff` | Perubahan harus terbaca sebagai daftar `before -> after` + hash, bukan dump | coddy.tech/vs/terraform-vs-ansible; khimananda.com declarative guide |
| Ansible inventory / `rostr` (YAML, CLI-first) | Inventaris milik user, ringan, single binary, tanpa SaaS | github.com/wnstify/rostr |
| `sigma` (fleet lintas provider kecil) | Tag/region/status per node, armada banyak provider | github.com/lai3d/sigma |
| `server-inventory` (self-hosted) | Tidak ada kredensial/topologi dikirim ke pihak ketiga | github.com/rushikeshsakharleofficial/server-inventory |
| Kaltimedia / HostMyCode (drift) | Deteksi drift = tujuan utama; tampilkan state & hash | kaltimedia.com; HostMyCode 2026 |
| Liquid Web VPS Trends | Keluhan kontrol/konfigurasi terbatas (38%) → spec deklaratif + port/OS kustom | liquidweb.com/white-papers/vps-trends-report |
| Owner standard (rubhysant) | Interaksi terasa nyata: responsif, keyboard penuh, onboarding, aksesibilitas, ikon, desktop tanpa konsol | arahan owner 15:38 UTC |

## Log penutupan item per siklus

| Rilis | Item material yang ditutup | Bukti |
| --- | --- | --- |
| v0.2.0 | Q1/Q2 (spec diff deterministik + error handling) | tes + verifikator 9/9 PASS |
| v0.3.0 | Q1 (fleet quota deterministik, order-independent hash) | tes + verifikator 11/11 PASS |
| v0.3.1 | Q5/Q14 (dokumentasi visual README + arsip) | GIF/SVG/PNG/WebM+MP4 di `docs/assets/`, OPE-07 CLOSED |
| v0.3.2 | Q15 (riset domain nyata → keputusan) + Q16 partial (`.gitattributes` LF, verifikasi checksum Windows) | `docs/INSIGHTS-VPS.md` bersumber, `.gitattributes`, smoke Windows |
| v0.4.0 | Q6 + Q8 (desktop GUI native tanpa konsol, ikon aplikasi, `.desktop`), Q9 partial (keyboard + kontras) | smoke GUI `xvfb-run` + Windows CI, ikon di arsip/README |
| v0.5.0 | Q7 (version manager/launcher + data aman), screenshot GUI nyata di README | tes `enxio vm` + CLI, smoke arsip install via `enxio vm`, `screenshot-gui.png` |
| v0.6.0 | Validasi spec lanjutan (konflik port, slug label/nama/OS, kapasitas nol), Q20 partial (`spec --json`) | tes + verify.sh (spec invalid ditolak dengan pesan jelas) |
| v0.6.1 | Q9 (tema terang/gelap, skala font, view help via Tab, prefs), OPE-19 pesan slug 64 char | unit test + smoke Xvfb light/large/help |
| v0.6.2 | OPE-20 (judul help em-dash → ASCII, guard test string GUI ASCII) | unit test + smoke Xvfb |
| v0.6.3 | Screenshot tema terang/view help di README (bukti Q9 dari arsip v0.6.2) | capture X11 nyata + smoke arsip |
| v0.7.0 | Q20 DONE (`trace export --json`, `trace append`), export_hash deterministik | unit test core + CLI + verify.sh + smoke arsip |
| v0.7.1 | OPE-21: `trace export --json` exit 1 saat chain invalid (konsisten dengan mode human) | unit test CLI + smoke arsip |
| v0.7.2 | Q19 DONE: benchmark deterministik 120 spec + 120 node (`enxio bench`, `scripts/bench.sh` di CI) | unit test core/router/CLI + bench.sh + smoke arsip |
| v0.7.3 | Q17 DONE (hint actionable di semua error validasi + CLI read/parse), Q18 DONE (help per subcommand + `enxio help <cmd>`) | unit test + verify.sh + smoke arsip |
| v0.8.0 | Q21: router attestation/challenge record offline (`router attest`, `router check-attestation`) | unit test router + CLI + verify.sh + smoke arsip |
| v0.8.1 | Q22: router plan diff + rollback manifest (`router diff`, `router rollback`) | unit test + CLI + verify.sh + smoke arsip |
| v0.8.2 | Q15 berkala: riset domain 2027-01-02 (10 sumber publik 2026: hash drift, provenance, dry-run, rollback, higiene rahasia) | `docs/INSIGHTS-VPS.md` + keputusan siklus berikutnya |
| v0.8.3 | Q23: `router reconfigure --dry-run` + alur provenance trace | tes CLI + verify.sh + smoke arsip |
| v0.8.4 | Q24: `enxio-app` fleet view (`--page fleet`, Tab overview→fleet→help) | tes unit + verify.sh + smoke arsip |
| v0.8.5 | Screenshot fleet view di README (`docs/assets/screenshot-gui-fleet.png`, capture X11 v0.8.4) | capture nyata + smoke arsip |
| v0.9.0 | Q25: shortcut keyboard langsung `O`/`F`/`H` di GUI + footer/help | tes unit + smoke GUI |
| v0.9.1 | OPE-22: `--once --page help` mencetak teks help deterministik (helper `once_text`) | tes unit + verify.sh + smoke arsip |
| v0.9.2 | Refresh screenshot CLI + dashboard dari arsip v0.9.1 (attest/check-attestation, fleet view) | capture nyata + smoke arsip |
| v0.10.0 | Q26: status bar/footer dinamis (daemon + trace) di GUI | tes unit + smoke GUI |
| v0.10.1 | Screenshot fleet README di-refresh dari arsip v0.10.0 (footer status bar dinamis) | capture nyata + smoke arsip |
| v0.11.0 | Q27: provenance `--trace` pada reconfigure/rollback (diff_hash ke proof trace) | tes CLI + verify.sh + smoke arsip |
| v0.11.1 | Perluas provenance `--trace` ke `router merge`/`split` | tes CLI + verify.sh + smoke arsip |
| v0.12.0 | Q28: `enxio audit` laporan deterministik dua visi (`--json`, `--trace`, `audit_hash`) | tes CLI + verify.sh + smoke arsip |
| v0.12.1 | Screenshot CLI README di-refresh dari arsip v0.12.0 (audit + provenance `--trace`) | capture nyata + smoke arsip |
| v0.13.0 | Q29: `enxio audit --state-dir <dir>` (auto `daemon.trace`, JSON identik) | tes CLI + verify.sh + smoke arsip |
| v0.13.1 | Q30: view audit di `enxio-app` (`--page audit`, tombol `A`, audit_hash identik CLI) | tes unit + verify.sh + smoke arsip |
| v0.13.2 | OPE-23 fixed: dispatch tombol `A` di X11 (`0x61/0x41`) + Win32 (`VK_A`), helper `page_for_keysym`/`page_for_vk` teruji | tes unit + verify.sh + smoke arsip |
| v0.14.0 | Screenshot audit view di README (`docs/assets/screenshot-gui-audit.png`, capture live arsip v0.13.2) + smoke wajib aset | capture nyata + smoke arsip |
| v0.15.0 | Q31: `enxio spec plan` rencana provisioning deterministik (`executed=false`, `plan_hash`) | tes core + CLI + verify.sh + smoke arsip |
| v0.15.1 | OPE-24 fixed (docs): kode keluar `spec plan` untuk file hilang = rc=1 + hint, argumen hilang = rc=2; tes CLI ditambah | docs + tes CLI + smoke arsip |
| v0.16.0 | Q32: `enxio router plan --json` (steps/health kanonik, `executed=false`, `plan_hash`) | tes router + CLI + verify.sh + smoke arsip |
| v0.17.0 | Screenshot CLI README di-refresh dari arsip v0.16.0 (`spec plan`, `router plan`, `audit --state-dir`) | capture nyata + smoke arsip |
| v0.17.1 | OPE-25 fixed (docs/a11y): alt text README screenshot CLI disesuaikan dengan isi gambar v0.16.0 | docs + smoke arsip |
| v0.18.0 | Q33: `enxio vault refs` inventaris handle `vault:` + `refs_hash` (tanpa secret) | tes CLI + verify.sh + smoke arsip |
| v0.19.0 | Q34: `enxio capsule verify` verifikasi capsule materialize + `capsule_hash` | tes unit + CLI + verify.sh + smoke arsip |
| v0.20.0 | Q35: connector trait + `enxio router simulate` (mock loopback offline, `simulation_hash`) | tes router + CLI + verify.sh + smoke arsip |
| v0.21.0 | Screenshot CLI README di-refresh dari arsip v0.20.0 (`router simulate`, `vault refs`, `capsule verify`, `audit --state-dir`) + alt text sinkron | capture nyata + smoke arsip |
| v0.22.0 | Q36: `enxio vault init/check` — vault file 0600, resolusi handle, redaksi nilai secret | tes CLI + verify.sh + smoke arsip |
| v0.23.0 | Screenshot fleet README di-refresh dari arsip v0.22.0 (header v0.22.0, footer `[O/F/A/H]`, status live) | capture nyata + smoke arsip |
| v0.24.0 | Q37: `enxio doctor` diagnosa state dir read-only + `doctor_hash` | tes CLI + verify.sh + smoke arsip |
| v0.25.0 | Screenshot CLI README di-refresh dari arsip v0.24.0 (`vault init/check`, `capsule verify`, `doctor`) + alt text sinkron | capture nyata + smoke arsip |
| v0.26.0 | Q38: `enxio capsule plan --json` (policy kanonik + `policy_hash`) | tes unit + CLI + verify.sh + smoke arsip |
| v0.27.0 | Q39: `spec validate` fleet manifest + `--json`, hint jelas untuk `show`/`plan` pada fleet | tes CLI + verify.sh + smoke arsip |
| v0.28.0 | Q40: `enxio capsule run` — eksekusi di work dir capsule dengan env bersih + audit exec-start/exec-exit | tes unit + CLI + verify.sh + smoke arsip |
| v0.29.0 | Q41: tolak nama spec duplikat di fleet manifest (validasi identitas unik) | tes core + verify.sh |
| v0.30.0 | Screenshot CLI README di-refresh dari arsip v0.29.0 (`spec validate` fleet, `capsule run`, `capsule verify`, `router simulate`, `doctor`) + alt text sinkron | capture nyata + smoke arsip |
| v0.31.0 | Q42: `capsule run --net-none` isolasi user+net namespace Linux opt-in via `unshare -rn` + capability probe jujur | tes unit + CLI + verify.sh + smoke arsip |
| v0.32.0 | Q43: `capsule capabilities [--json]` capability matrix isolasi + probe nyata + `capabilities_hash` | tes unit + CLI + verify.sh + smoke arsip |
| v0.13.x (rencana) | Fitur lanjutan & screenshot audit view | tes + docs |
| v0.7.x (rencana) | Q19 benchmark armada besar, `trace export/append` JSON, Q17/Q18 (hint error, help per subcommand), router attestation/plan diff | tes + benchmark + docs |

## Standar pengalaman inti (acuan owner, setara rubhysant)

- **Deterministik & jujur:** setiap output bisa diverifikasi ulang; label FAKTA vs SIMULASI
  eksplisit; tidak ada klaim fisik yang tidak terukur.
- **Cepat terasa:** perintah selesai instan, tanpa daemon wajib untuk CLI.
- **Aman secara default:** opt-in, default-deny, tanpa scanning, tanpa secret di manifest/log.
- **Ramah pemula:** README dengan visual, contoh siap pakai, pesan error actionable.
- **Desktop terasa nyata:** dobel-klik membuka jendela, ikon jelas, error masuk log/dialog.
