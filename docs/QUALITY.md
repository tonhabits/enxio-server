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
| Q6 | App desktop sejati: dobel-klik jalan, tanpa jendela konsol, error jelas di log/dialog | OPEN | Target v0.4.x: GUI native Linux X11 + Windows Win32, `#![windows_subsystem = "windows"]`, log `~/.enxio/logs/enxio-app.log`, `.desktop` entry |
| Q7 | Version manager/launcher: pilih, switch, reinstall versi; data user aman | OPEN | Target v0.4.x: `enxio vm list/install/use/reinstall/current`, store `~/.enxio/versions/`, data di `~/.enxio/data/` tidak disentuh |
| Q8 | Ikon aplikasi menarik: jendela + `.ico`/`.png`, dipakai di app/README/arsip | OPEN | Target v0.4.x: `assets/icons/` (png multi-size + ico), `_NET_WM_ICON` (X11), `WM_SETICON` (Win32), embed README |
| Q9 | Aksesibilitas: kontras tinggi, keyboard penuh, target sentuh besar, tanpa motion wajib | OPEN | Didesain bersama GUI: `q`/`Esc` tutup, `r`/F5 refresh, palet aman colorblind (hijau/biru/ungu + teks), ukuran font besar, tanpa animasi wajib |
| Q10 | Aplikasi ringan & cepat (tanpa dependensi eksternal rapuh) | DONE | 0 crate eksternal; binary rilis ~0.4–0.6 MB; perintah < 50 ms |
| Q11 | Offline / tanpa jaringan & tanpa telemetri | DONE | 0 `std::net`; verifikator grep jaringan/exec/unsafe = 0 (sebelum GUI) |
| Q12 | Higiene rilis: arsip Linux+Windows, checksum, smoke arsip, release notes bukti | DONE | release workflow + `scripts/smoke-release.sh`; verifikator harness 11/11 PASS |
| Q13 | Cross-platform CI (Linux/Windows/macOS) | DONE | GitHub Actions matrix hijau tiap PR; release assets 2 OS |
| Q14 | Dokumentasi visual: animasi + screenshot + klip | DONE | `docs/assets/` (GIF 91 KB, SVG, 2 PNG, WebM+MP4); OPE-07 CLOSED |
| Q15 | Riset domain nyata (pemakaian/kompetitor/standar) → keputusan fitur | DONE (berkala) | `docs/INSIGHTS-VPS.md`; diperbarui tiap siklus |
| Q16 | Arsip rilis byte-identik antar OS (tanpa CRLF) + checksum Windows terverifikasi | DONE | `.gitattributes` `* text=auto eol=lf` + binary markers; smoke Windows memverifikasi tiap entri `SHA256SUMS.txt` via `Get-FileHash` (v0.3.2) |
| Q17 | Pesan error menyebut field/konteks + tindakan perbaikan | PARTIAL | Validator menyebut field (`capacity.ram_gb`, `port.web`); tambahkan hint perbaikan & lokasi file/baris di v0.4.x |
| Q18 | `--help`/usage lengkap untuk semua subcommand | PARTIAL | Root usage lengkap; tambahkan help per subcommand (`enxio spec --help`, dst.) di v0.4.x |
| Q19 | Kinerja armada besar (100+ spec/node) tetap instan & deterministik | OPEN | Benchmark deterministik di CI (v0.4.x) |
| Q20 | Export trace/diff untuk review (mis. JSON) agar bisa ditempel ke PR | OPEN | `enxio trace export` / `spec diff --json` di v0.4.x |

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
| v0.4.x (rencana) | Q6/Q7/Q8/Q9 (desktop GUI native, version manager, ikon, aksesibilitas) | screenshot GUI, tes vm, ikon di arsip |

## Standar pengalaman inti (acuan owner, setara rubhysant)

- **Deterministik & jujur:** setiap output bisa diverifikasi ulang; label FAKTA vs SIMULASI
  eksplisit; tidak ada klaim fisik yang tidak terukur.
- **Cepat terasa:** perintah selesai instan, tanpa daemon wajib untuk CLI.
- **Aman secara default:** opt-in, default-deny, tanpa scanning, tanpa secret di manifest/log.
- **Ramah pemula:** README dengan visual, contoh siap pakai, pesan error actionable.
- **Desktop terasa nyata:** dobel-klik membuka jendela, ikon jelas, error masuk log/dialog.
