# Handoff: Featherpaper (live wallpaper Windows yang sangat ringan)

Terakhir diperbarui: 30 Nov 2026. Status: **prototipe beta-v0.0.1 sudah jalan di PC pengguna dan sudah diukur.**

> Di chat baru, minta pengguna meng-upload `src/main.rs` dan `.github/workflows/release.yml` dari repo GitHub-nya, karena file buatan chat sebelumnya tidak ikut terbawa.

## Tujuan
Bikin app mirip Lively Wallpaper tapi jauh lebih ringan (CPU/RAM/GPU sekecil mungkin).
Platform: Windows. Core: Rust (paling ringan saat jalan, aman memori, API Windows lewat crate `windows`).
Nama: **Featherpaper**. Repo GitHub privat bernama `Featherpaper` (pengguna memakai GitHub Desktop).
Lingkungan uji pengguna: Windows 10 (build 19045), 2 monitor 1920x1080.

## Keputusan yang sudah diambil
- Fokus awal: video, GIF, gambar. Web wallpaper, shader, dan fitur interaktif ditunda (sumber beban terbesar).
- Engine wallpaper terpisah dari UI, supaya UI bisa ditutup tanpa memengaruhi wallpaper.
- Wallpaper ditempel di belakang ikon desktop (trik WorkerW), satu jendela per monitor.
- Pause otomatis berbasis event Windows (SetWinEventHook), bukan polling terus-menerus.
- Fullscreen exclusive dan borderless diperlakukan sama: pause kalau ada jendela yang menutupi seluruh monitor (toleransi 2 px), dicek per monitor.
- Default pause per monitor; opsi `--pause-all` untuk pause semua monitor.
- Jendela yang diabaikan saat deteksi: Progman, WorkerW, Shell_TrayWnd, Shell_SecondaryTrayWnd, jendela wallpaper sendiri, CEF-OSC-WIDGET, jendela cloaked, overlay click-through.
- Versi dan tag rilis disamakan: tag `beta-vX.x.x` dibuat otomatis dari `version` di `Cargo.toml`.
- UI jangan dibuat di atas WebView/Chromium (bertentangan dengan tujuan ringan); sebaiknya native atau sangat minimal.

## Arsitektur kode saat ini (`src/main.rs`, satu file)
- `find_wallpaper_parent()`: kirim pesan 0x052C ke Progman, cari WorkerW (susunan klasik; cadangan untuk Windows 11 24H2 di mana WorkerW jadi anak Progman).
- `list_monitors()`: EnumDisplayMonitors, **dibaca sekali saat start**. Jendela anak dibuat per monitor (kelas `FeatherpaperWall`, window proc `wall_proc` yang membungkus `DefWindowProcW`).
- `spawn_mpv()`: satu proses `mpv.exe` per monitor dengan `--wid=<hwnd>`, `--loop-file=inf`, `--no-audio`, `--hwdec=auto-safe`, `--panscan=1.0`, `--input-ipc-server=\\.\pipe\featherpaper-N`, dan beberapa opsi hemat.
- Pause/resume dikirim ke mpv lewat named pipe (`set_property pause true/false`).
- `scan_covered()`: EnumWindows, cari jendela yang menutupi seluruh monitor; hasilnya per monitor.
- Loop utama: `MsgWaitForMultipleObjects` (tidur sampai ada event, maksimal 2 detik), debounce 100 ms, flag `DIRTY` diset oleh hook event.
- Argumen: `featherpaper.exe <video> [--pause-all] [--mpv <path>]`. Ctrl+C membersihkan proses mpv.
- Crate `windows` dipatok **0.58**. Satu error kompilasi sudah diperbaiki (DefWindowProcW tidak bisa dipakai langsung sebagai window proc).

## Rilis (GitHub Actions)
- `.github/workflows/release.yml`: runner `windows-latest`, `cargo build --release`, download mpv terbaru dari shinchiro/mpv-winbuild-cmake (pola `mpv-x86_64-2*.7z`), kemas `featherpaper.exe` + `mpv.exe` + dll + README jadi zip, buat **pre-release**.
- Trigger: tombol manual "Run workflow" atau push tag `beta-v*` (harus sama dengan versi di `Cargo.toml`, kalau beda build digagalkan).
- Build dan rilis `beta-v0.0.1` **sudah berhasil**.

## Hasil uji di PC pengguna (angka dari Task Manager, tab Details)
| Skenario | featherpaper.exe | tiap mpv.exe (ada 2) |
|---|---|---|
| GIF kecil (resolusi rendah, gambar pecah) | ~0,7 MB RAM, CPU 0, GPU 0 | ~68-70 MB RAM, CPU 0, GPU 0 |
| Video 1080p 60 fps | ~0,7 MB RAM, CPU 0, GPU 0 | ~77 MB RAM, CPU 0, GPU ~4% |

- Total sekitar 154 MB RAM untuk video 1080p60, hampir semuanya dari dua proses mpv.
- CPU tetap 0 untuk video 1080p60, yang mengindikasikan hardware decoding aktif (belum diverifikasi langsung).
- Belum diketahui: kodek video yang dipakai, apakah ada monitor yang sedang pause saat diukur, dan **pembanding Lively Wallpaper dengan file yang sama (belum diukur)**.
- Dibuktikan jalan: wallpaper di belakang ikon di 2 monitor; pause per monitor saat video fullscreen di Monitor 1 (Monitor 2 tidak ikut pause). Log console: `[Monitor 1] PAUSE (ditutup: <judul jendela>)`.

## Masalah dan keterbatasan yang diketahui
1. **Celah exclusive fullscreen:** kalau game mengganti resolusi, ukuran jendelanya lebih kecil dari ukuran monitor yang dicatat saat start, jadi pause tidak terpicu. Perlu baca ulang ukuran monitor tiap pengecekan dan tanggapi perubahan resolusi. (Pengguna minta ditunda dulu.)
2. Teks log `(ditutup: ...)` mengambil judul dari monitor pertama yang tertutup, bukan monitor yang sedang di-pause. Hanya memengaruhi teks log.
3. `featherpaper.exe` yang dibuka tanpa argumen langsung menutup jendela console (hanya mencetak petunjuk), membingungkan pengguna awam. Perlu menunggu tombol sebelum menutup saat error/tanpa argumen.
4. mpv per monitor menambah RAM (~77 MB per monitor untuk video 1080p60).
5. Kalau Featherpaper di-kill paksa, `mpv.exe` bisa tersisa (solusi: Job Object dengan KILL_ON_JOB_CLOSE).
6. Colok/cabut monitor atau ganti resolusi belum ditangani.
7. Taskbar auto-hide membuat app yang di-maximize dianggap fullscreen (wallpaper pause, wajar).
8. Overlay tertentu bisa menyebabkan pause salah; tambahkan ke daftar abaikan kalau ketemu.
9. GIF tidak bisa hardware decoding; GIF besar bisa menaikkan CPU. Saran: konversi ke mp4/webm.
10. Belum ada batas FPS, UI, tray, library, pengaturan, jalan otomatis saat Windows start.

## Usulan v0.0.2 (belum dikerjakan; pengguna sempat diminta konfirmasi)
- Pangkas opsi mpv (matikan config, script, ytdl, cache yang tidak dipakai) lalu ukur ulang.
- Opsi `--free-on-pause`: tutup proses mpv saat pause lama (RAM kembali ~150 MB saat main game), jalankan lagi saat resume. Konsekuensi: jeda sekitar sedetik dan animasi mulai dari awal.
- Perbaiki teks log (judul jendela untuk monitor yang benar).
- Jendela console menunggu tombol saat error atau tanpa argumen.
- Versi di `Cargo.toml` jadi `0.0.2` (tag `beta-v0.0.2` otomatis).
- Setelah itu pengguna ukur ulang dengan cara yang sama.

## Rencana lebih jauh (urutan usulan)
1. Tray icon minimal dan opsi jalan otomatis saat Windows start (supaya tidak perlu CMD).
2. Batas FPS, penanganan monitor berubah, Job Object.
3. Ganti mpv dengan pemutar yang jalan langsung di dalam program (libmpv in-process atau Media Foundation + D3D11) kalau RAM masih terlalu besar. Pekerjaan terbesar.
4. UI ringan berdasarkan desain Stitch, dipangkas ke fitur inti. Ikon `.ico` yang benar.

## Desain UI (dari Google Stitch, sudah ada di zip pengguna)
- Tema gelap, aksen coral/pink ("Warm Sunset Mica"), layar library, settings, menu tray. Ikon: bulu putih dengan sudut kertas terlipat.
- Thumbnail kosong dan angka CPU/RAM di mockup hanya contoh AI. Versi di mockup tidak konsisten (v1.4, v1.4.2).
- Ikon perlu dicek terbaca di 16x16 dan 32x32, background transparan, dan dikonversi ke `.ico`.
- Fitur mockup yang terlalu berat untuk tahap awal: tab Interactive/shader, Export Diagnostic Log, Frametime Jitter, hotkey global.

## Konteks tambahan
Ide asalnya: launcher game ala LaunchBox dengan fitur "game booster". Kesimpulan awal: booster umumnya oversold, launcher harus ringan, fitur boost opt-in dan transparan. Ide itu terpisah dari Featherpaper tapi bisa nyambung nanti (wallpaper yang pause/menutup diri otomatis saat game jalan).

## Pembaruan 30 Nov 2026 (v0.2.0): UI ditulis ulang mengikuti Stitch + fitur baru
**Belum dikompilasi dan belum diuji** (dibuat tanpa toolchain Rust). Kalau build GitHub Actions gagal, kirim log errornya.

- `src/ui/main.rs` ditulis ulang (egui/eframe 0.29): sidebar berikon (Library, Displays, Favorites, Settings), title bar dengan pill status engine, kartu wallpaper (gambar sampai tepi, lencana Display N, hati favorit, tombol D1/D2/Semua saat hover, hapus), chip filter + pencarian, area drop file, bar player melayang (prev/next, jalan/hentikan, pilih D1/D2, volume), halaman Displays dengan chip pilihan wallpaper, Settings dengan kartu berikon, saklar dan slider gradasi, bar "belum diterapkan".
- Semua ikon digambar lewat painter. Font: Plus Jakarta Sans static kalau ada di folder `fonts` samping exe, kalau tidak Segoe UI/Consolas bawaan Windows.
- Terapkan/hentikan engine sekarang di thread latar (UI tidak macet); memilih wallpaper dari kartu langsung menerapkan.
- Config baru: `fav` per wallpaper, `scale`, `volume`, `pause_battery`.
- Engine (`src/main.rs`) menerima `--scale fill|fit|stretch`, `--volume 0-100` (suara hanya dari monitor pertama), `--pause-battery` (GetSystemPowerStatus). Cargo.toml: versi 0.2.0 dan fitur `Win32_System_Power`.
- Workflow menyalin `assets/fonts/*.ttf` ke `stage/fonts` kalau ada.
- Belum ada: batas FPS, menu tray bergaya Stitch (tray masih menu Windows bawaan), telemetri CPU/GPU, tab Interactive/shader, hotkey global, pause saat layar sleep/maximized.


## Pembaruan 1 Des 2026 (UI v2, mengikuti screenshot pengguna)

**Status: belum dikompilasi oleh asisten (tidak ada toolchain Rust di chat). Build GitHub Actions yang terakhir dilihat hanya gagal karena file salah tempat (lihat "Aturan lokasi file"), bukan karena kode UI.** Kalau build gagal, minta pengguna kirim log errornya.

### Aturan lokasi file (penting, sudah pernah salah)
- `src/main.rs` = **engine** (wallpaper di belakang ikon desktop). Jangan ditimpa file UI.
- `src/ui/main.rs` = **aplikasi UI** (egui). Semua perubahan tampilan dilakukan di file ini saja.
- `include_bytes!("../../assets/icon-256.png")` hanya valid dari `src/ui/`. Kalau error "couldn't read src\../../assets/icon-256.png", berarti kode UI tertimpa ke `src/main.rs`.
- Seluruh proyek dikirim sebagai satu folder `Featherpaper/` supaya tidak salah menimpa.

### Yang berubah di `src/ui/main.rs`
- **Tampilan:** jendela transparan bersudut membulat (`with_transparent(true)`, `clear_color` transparan, latar digambar di `paint_window_bg`). Dominan hitam dengan semburat maroon tipis (`glow`, dipotong ke bentuk jendela lewat `clip_convex`). Sidebar panel melayang membulat. Menu aktif = pil gradasi. Aksen: CORAL/GRAD0/NAV0/NAV1.
- **Pengaturan:** baris lebar dengan ikon outline (Gear, Scale, Volume, PauseBars, BatteryPlus, Chip, Grid), pilihan skala berupa pil Isi/Ukur/Rangkap (nilai config tetap `fill`/`fit`/`stretch`).
- **Library:** kartu bergambar penuh, border pink saat dipakai. Tombol di kartu: hapus, preview (play/pause), pakai (centang), dan menu "...". Tombol tambah berupa FAB kanan bawah (`fab_at`, `fab`).
- **Pesan sukses dihapus** ("Wallpaper diterapkan/dihentikan"); pesan error tetap muncul di bawah header.
- **Preview di kartu:** klik kartu tidak menerapkan. `make_preview` menjalankan mpv (`--vo=image`, 10 fps, maks 36 frame, lebar 420) ke folder sementara, lalu dimuat sebagai tekstur dan diputar berulang di kartu (hanya satu kartu pada satu waktu). Frame dibuang saat preview berhenti.
- **Cache file:** wallpaper baru disalin di thread latar ke `%APPDATA%\Featherpaper\library\<hash>.<ext>` (`import_file`, `Ev::Imported`). Setelah selesai, `Item.path` dan `assigned` diganti ke path salinan. Wallpaper lama dimigrasi saat start (`migrate`), dan salinan yatim dibersihkan saat start. Selama menyalin kartu menampilkan "Menyalin...".
- **Diagram monitor** di kartu (`mon_layout`): posisi, ukuran, dan orientasi dari `EnumDisplayMonitors` (`Mon` sekarang punya `x`, `y`). Hijau = dipakai wallpaper itu. Nomor monitor = urutan kiri ke kanan (sama dengan urutan di engine), bukan monitor utama.

### Belum dikerjakan / perlu dicek
- Semua perubahan di atas belum diuji jalan; cek tampilan, preview, dan penyalinan file di PC pengguna.
- Preview butuh `mpv.exe` di samping `featherpaper-ui.exe` (sama seperti pembuatan thumbnail).
- Preview hanya beberapa detik pertama dan tanpa suara; bukan pemutar penuh.
- File besar butuh waktu disalin; belum ada indikator progres (hanya "Menyalin...").
- Duplikat jendela Skala di header Pengaturan (ada di screenshot) sengaja tidak dibuat.
- Resize jendela dari tepi belum diverifikasi (jendela tanpa bingkai).
- Item lama dari rencana (batas FPS, tray bergaya baru, telemetri, hotkey) masih belum ada.


## Pembaruan 2 Des 2026 (v0.3.0)
**Belum dikompilasi/diuji (tidak ada toolchain Rust di chat). Kalau build gagal, kirim log errornya.**
- Catatan: daftar "Masalah dan keterbatasan" di atas sebagian sudah usang. Sudah ada di kode: tray, Job Object, hemat RAM (`--free-on-pause`), baca ulang monitor + restart saat susunan berubah, console menunggu Enter saat error.
- Baru: `--fps N` (engine memakai `--vf=fps=N` di mpv; bisa mematikan hwdec penuh, ukur dulu) dan `--pause-screen-off` (notifikasi `GUID_CONSOLE_DISPLAY_STATE` lewat jendela tray). UI: baris "Batas FPS" dan "Pause saat layar mati" di Pengaturan, config `fps` dan `pause_screen_off`.
- Masih belum ada: telemetri CPU/RAM di UI, hotkey global, menu tray gaya Stitch, indikator progres penyalinan file, tab Interactive/shader, pause saat sesi terkunci.

### Widget desktop (v0.3.0, belum diuji)
- Program terpisah `featherpaper-widget.exe` (src/widget/main.rs): jendela tanpa bingkai + WebView2 (crate `webview2-com` 0.33, cocok dengan windows 0.58). Dipakai bersama `widgets/todo.html` dan `widgets/notes.html`.
- Dibuild opsional lewat fitur Cargo `widgets` (workflow: langkah "Build widget (opsional)" dengan continue-on-error), supaya error WebView2 tidak menggagalkan rilis wallpaper/UI.
- Data (localStorage) dan posisi di `%APPDATA%\Featherpaper\widgets\`. Error dicatat di `error.log` di folder itu.
- UI: Pengaturan > Widget (config `widget_todo`, `widget_notes`). `--autostart` ikut menjalankan widget yang aktif.
- Catatan desain: widget memakai jendela biasa (bukan HWND_BOTTOM) karena HWND_BOTTOM menaruhnya di belakang Progman (hilang di balik desktop). Tidak ada resize, ukuran tetap.
- Perlu WebView2 Runtime (sudah ada di Windows 10/11 terbaru).

### Wallpaper HTML (v0.3.0, belum diuji)
- Library menerima `.html/.htm`. Item menunjuk file asli (tidak disalin ke library, karena halaman memuat file lain di foldernya); tanpa thumbnail/preview, kartu pakai placeholder dengan nama.
- Engine (`is_html` di src/main.rs): item html tidak dijalankan lewat mpv, tapi `featherpaper-widget.exe wallpaper <file> <hwnd wall>`. Widget host membuat jendela anak (WS_CHILD) di jendela wall milik engine, persis pola mpv `--wid`, lalu WebView2 mengisinya.
- Pause: engine menyembunyikan jendela wall (SW_HIDE); host mengecek `IsWindowVisible(induk)` tiap 500 ms lalu `SetIsVisible(false)` (render dan timer halaman dibatasi Chromium). `--free-on-pause` tetap bekerja (proses host ditutup lalu dijalankan lagi).
- Host menutup diri kalau jendela wall induk hilang (engine mati). Proses host ikut Job Object engine.
- Halaman dipetakan ke `https://featherpaper.wallpaper/<file>` (virtual host ke folder HTML) supaya fetch/modul ES jalan; kalau pemetaan gagal dipakai `file://`.
- Belum ada: input mouse ke halaman (wallpaper di belakang ikon desktop tidak menerima klik), thumbnail kartu dari screenshot halaman, pilih folder (saat ini pilih file index.html).
- Contoh uji: `samples/wallpaper-contoh/index.html`.


## Pembaruan 4 Des 2026 (v0.3.1)
**Belum dikompilasi/diuji (tidak ada toolchain Rust di chat). Kalau build gagal, kirim log errornya.**
- Baru: `--pause-lock` (engine pause saat sesi Windows dikunci, Win+L). Memakai `WTSRegisterSessionNotification` pada jendela tray, pesan `WM_WTSSESSION_CHANGE` (lock=7, unlock=8). Cargo.toml: fitur windows `Win32_System_RemoteDesktop`, versi 0.3.1.
- UI: baris "Pause saat Windows dikunci" di Pengaturan > Hemat daya (config `pause_lock`).
- Masih belum ada: telemetri CPU/RAM di UI, hotkey global, menu tray gaya Stitch, indikator progres penyalinan file, tab Interactive/shader, thumbnail kartu wallpaper HTML, input mouse ke wallpaper HTML, ganti mpv (paling akhir).


## Aturan pengiriman file (permintaan pengguna, 4 Des 2026) - WAJIB DIIKUTI
- Setiap pembaruan dikirim sebagai **satu folder `Featherpaper/`** (dan satu zip berisi folder itu), berisi **hanya file yang berubah** dengan struktur path yang sama seperti repo (contoh: `Featherpaper/src/main.rs`, `Featherpaper/src/ui/main.rs`, `Featherpaper/Cargo.toml`).
- Pengguna tinggal menimpa folder itu ke repo, tanpa memindahkan file satu per satu. Jangan kirim file lepas-lepas.
- `HANDOFF.md` dan `README.md` ikut disertakan setiap kali ada perubahan fitur.
- Ingat: `src/main.rs` = engine, `src/ui/main.rs` = UI (jangan tertukar).


## Pembaruan 4 Des 2026 (v0.4.0): widget kaca + Pomodoro
**Belum dikompilasi/diuji (tidak ada toolchain Rust di chat). Kalau build gagal, kirim log errornya.** Widget dibuild opsional (continue-on-error), jadi kegagalan di `src/widget/main.rs` hanya membuat widget tidak ikut terpasang.

Keputusan pengguna: widget berupa jendela terpisah (bukan satu scene meja); gaya visual utama **kaca transparan**; widget **mati saat tertutup** fullscreen/borderless/exclusive, kecuali yang berhubungan dengan waktu (Pomodoro/jam) yang tetap jalan; saat Pomodoro selesai: **bunyi + notifikasi**.

### Yang dikerjakan
- `widgets/pomodoro.html` (baru): widget kaca. Waktu berbasis jam selesai pasti (`endAt`), state di localStorage (`featherpaper.pomodoro.v1`). Pengaturan di panel roda gigi: durasi fokus/istirahat/panjang, sesi per siklus, bunyi, notifikasi, kegelapan kaca, tombol tes. Halaman menandai diri dengan `<meta name="fp-glass" content="1">`.
- `src/widget/main.rs` (host):
  - Kaca: halaman dengan meta `fp-glass` -> latar WebView2 bening (A=0), blur-behind lewat `SetWindowCompositionAttribute` (ACCENT_ENABLE_BLURBEHIND=3, tanpa tint; tint dibuat CSS). Windows 10 (build < 22000): sudut dibulatkan lewat `SetWindowRgn` (radius 20 px CSS x DPI); Windows 11 memakai DWM. URL diberi `?blur=0|1` supaya halaman memilih tint bawaan.
  - Blur dibaca dari `%APPDATA%\Featherpaper\config.json` (`glass_no_blur`, default blur nyala).
  - Tertutup fullscreen: `SetWinEventHook` (sama seperti engine) memicu timer debounce 150 ms -> `update_cover` (EnumWindows, kelas diabaikan: Progman, WorkerW, taskbar, FeatherpaperWall/Tray/Widget, CEF-OSC-WIDGET; cloaked dan click-through dilewati) pada monitor tempat widget berada -> `SetIsVisible(false/true)`. Cek cadangan tiap 5 detik.
  - Alarm: halaman mengirim `alarm|<epoch_ms>|<bunyi 0/1>|<notif 0/1>|<judul>|<teks>` atau `alarm|clear`. Host menyimpan satu alarm, timer 1 detik memeriksa, lalu bunyi (`MessageBeep`, 3x) dan notifikasi (balon ikon tray, `Shell_NotifyIconW`, ikon dihapus setelah 15 detik).
  - Ukuran bawaan `pomodoro` 320x400, posisi kiri atas.
- `src/ui/main.rs`: config `widget_pomodoro`, `glass_no_blur`; baris Pengaturan > Widget "Pomodoro (kaca)" dan "Blur pada widget kaca"; `--autostart` ikut menjalankan Pomodoro.
- Versi 0.4.0 (juga membawa perubahan 0.3.1: `--pause-lock`).

### Belum dikerjakan / perlu dicek
- Semua belum diuji jalan: cek apakah latar benar-benar bening dan blur terlihat di Windows 10, apakah sudut membulat rapi, apakah bunyi dan notifikasi muncul saat tertutup game, dan apakah widget kembali menyala setelah keluar dari fullscreen.
- `TrySuspend` WebView2 (menidurkan halaman penuh saat tertutup) belum dibuat; sekarang hanya `SetIsVisible(false)` (render berhenti, timer halaman diperlambat Chromium).
- To-do dan Catatan masih tema gelap lama (belum kaca); widget lain (jam, kalender, monitor sistem) belum ada.
- Alarm hanya satu per widget dan hilang kalau proses widget ditutup.
- Notifikasi di exclusive fullscreen bisa tertahan (Focus Assist/game), bunyi tetap terdengar.
- Blur memakai API tidak terdokumentasi; di Windows 10 geser widget bisa terasa berat.

### Perbaikan build 0.4.0 (4 Des 2026)
- Error E0106 di `src/ui/main.rs` (`widget_flag` kurang lifetime) sudah diperbaiki: `fn widget_flag<'a>(cfg: &'a mut Config, name: &str) -> &'a mut bool`. Kalau build `featherpaper-ui` lolos tapi engine atau widget gagal, kirim log errornya.


## Pembaruan 4 Des 2026 (v0.5.0): tab Widget (seperti Studio)
**Belum dikompilasi/diuji.** Permintaan pengguna: widget punya halaman sendiri seperti Studio, ada preview, dan pengguna bisa menambah widget sendiri. Pilihan preview: gambar statis dulu (disarankan Claude, disetujui "saran mu aja"); preview otomatis (host memotret dirinya lewat WebView2 CapturePreview) ditunda.

### Yang dikerjakan
- `src/ui/main.rs`: `Page::Widgets` + tab "Widget" di bilah atas. `widgets_page` menampilkan kartu (preview, judul, deskripsi, saklar; "Hapus" untuk widget buatan pengguna, "Bawaan" untuk bawaan) dan tombol "Tambah widget" (pilih .html), "Dari folder" (folder dengan index.html), "Buka folder widget". Daftar dibaca ulang tiap tab dibuka (`scan_widgets`). Bawaan dibaca dari `widgets\` di samping exe; milik pengguna dari `%APPDATA%\Featherpaper\widgets\user` (`user\<nama>.html` atau `user\<nama>\index.html`). Judul/deskripsi dari meta `fp-title`/`fp-desc`; preview dari `<nama>.png` (atau `preview.png` di folder).
- Aktif/mati: `widget_todo/notes/pomodoro` untuk bawaan, `widgets_on: Vec<String>` untuk buatan pengguna (`widget_is_on`/`set_widget_on`). `--autostart` menjalankan semuanya. `stop_widget` sekarang menerima `String`. Pengaturan > Widget kini hanya berisi saklar "Blur pada widget kaca".
- `src/widget/main.rs` (0.5.0): mencari file widget di folder bawaan lalu folder pengguna; nama widget yang memuat `/`, `\`, atau `..` ditolak; ukuran jendela dari meta `fp-size` (120..1400 px).
- `widgets/*.png` (baru): preview statis To-do, Catatan, Pomodoro (dibuat dengan PIL, bukan tangkapan layar asli). `widgets/*.html` diberi meta `fp-title`, `fp-desc`, `fp-size`.
- `.github/workflows/release.yml`: `cp widgets/* stage/widgets/` (supaya png ikut).
- `Cargo.toml` 0.5.0; README bagian Widget diganti dengan format widget buatan pengguna.

### Belum dikerjakan / perlu dicek
- **Widget host (`featherpaper-widget.exe`) belum terbukti ikut terbuild**: pengguna melaporkan exe-nya tidak ditemukan setelah v0.4.0. Menunggu log langkah "Build widget (opsional)" di GitHub Actions untuk memperbaiki error kompilasi.
- Status saklar mengikuti konfigurasi, bukan proses yang benar-benar jalan; kalau widget ditutup lewat tombol X-nya, saklar tetap menyala (belum disinkronkan).
- Widget buatan pengguna satu file tidak bisa memuat aset lain (pakai "Dari folder").
- Preview otomatis (potret dari host) belum ada.
- Seret-lepas file .html ke jendela masih menambah ke Library wallpaper, bukan ke Widget.

### Diagnosis build widget (4 Des 2026)
- Hasil run #28: build hijau tapi langkah "Build widget (opsional)" gagal (exit code 1), jadi `featherpaper-widget.exe` tidak ikut dirilis. Log errornya belum dibaca.
- Workflow diubah: langkah itu kini menulis log ke `widget-build.log`, memunculkan hingga 10 baris error sebagai Annotations, dan menaruh daftar error di Summary run. Kirim isi Annotations/Summary itu ke Claude untuk diperbaiki.

### Perbaikan build widget (v0.5.1, 4 Des 2026)
Error dari Annotations run (widget host tidak pernah terbuild sebelumnya, termasuk kode asli v0.3.0):
- `E0425 cannot find function MessageBeep` (2 tempat): fungsi itu tidak ada di jalur windows crate yang diimpor. Sekarang dideklarasikan sendiri di blok `extern "system"` (user32) dan dipanggil `MessageBeep(0x40)`.
- `E0277 ? couldn't convert webview2_com::Error` (4 tempat, pembuatan environment/controller WebView2): `webview2_com::Error` tidak mengimplementasikan `std::error::Error`. Diganti `.map_err(|_| "...".to_string())?`.
- Annotations dibatasi 10 baris dan sempat terisi baris "Compiling/Downloaded"; filter workflow diperketat (`: error[` / `: error:`) supaya hanya error asli yang tampil. Kalau masih ada error lain, kirim lagi isi Annotations/Summary.
- Versi 0.5.1.

### Perbaikan build widget (v0.5.2)
- Satu-satunya error yang tersisa di run sebelumnya: `E0433 cannot find type EventRegistrationToken` (`src/widget/main.rs`, pendaftaran `add_WebMessageReceived`). Diganti `let mut token = Default::default();` supaya tipenya mengikuti parameter fungsi (di webview2-com 0.33 bisa berupa i64). Versi 0.5.2.
- Error borrow-checker (kalau ada) baru muncul setelah error tipe hilang; kirim Annotations/Summary lagi kalau widget masih gagal terbuild.

### Perbaikan build widget (v0.5.3)
- Run v0.5.2: tidak ada error kompilasi lagi, tapi langkah widget tetap exit code 101 dan ringkasan kosong. Dugaan kuat: error linker. `SetWindowCompositionAttribute` (undocumented) tidak ada di user32.lib. Sekarang dimuat dinamis lewat `GetModuleHandleW` + `GetProcAddress` (`dll_proc`); `RtlGetVersion` juga dimuat dinamis (tidak lagi `#[link(name="ntdll")]`). Hanya `MessageBeep` yang masih lewat `extern` (ekspor resmi user32).
- Workflow: filter log kini juga menangkap baris `error:` tanpa awalan file, `LNK####`, `unresolved external`; ringkasan menyertakan 30 baris terakhir log supaya apa pun penyebabnya terlihat.
- Versi 0.5.3.


## Pembaruan 4 Des 2026 (v0.6.0): widget kaca seragam + Pomodoro baru
**Status:** build widget akhirnya lolos (kartu "Bawaan" tampil, v0.5.3). Versi ini belum dikompilasi/diuji di PC pengguna.

Masukan pengguna: (1) daftar widget dobel, (2) Pomodoro sudah sesuai harapan tapi To-do dan Catatan jendelanya beda, (3) ingin To-do dan Sticky Note tersambung ke Google (Catatan ke Google Keep), (4) Pomodoro lebih ringkas, panel pengaturan jangan transparan, pengaturan lebih lengkap dan bisa memilih elemen yang tampil, cara memilih waktu lebih kreatif.

### Yang dikerjakan
- **Duplikat (1):** salinan itu berasal dari "Tambah widget" yang dipakai pengguna sebelum widget bawaan terpasang (disimpan sebagai `<nama>-user`). `rescan_widgets` kini membersihkan otomatis nama `<bawaan>` dan `<bawaan>-user` dari folder pengguna (`is_builtin_duplicate`, `delete_user_widget_files`); impor yang namanya sama dengan widget bawaan ditolak dengan pesan (tidak lagi diberi akhiran `-user`).
- **Seragam (2):** `widgets/fp-glass.css` dan `fp-glass.js` (gaya kaca, geser lewat `#drag`, tutup lewat `#close`, `fp.setTint`). `todo.html` dan `notes.html` ditulis ulang bergaya kaca (meta `fp-glass`, ukuran 320x440 dan 320x360); logika dan kunci localStorage lama tetap (`featherpaper.todo.v1`, `featherpaper.notes.v1`).
- **Pomodoro (4):** ditulis ulang (300x360). Tampilan utama ringkas; roda mouse di atas angka mengubah durasi saat idle. Panel pengaturan solid (`--panel`), empat tab: Waktu (paket Klasik/Intens/Ringan/52-17, penggaris geser dengan tombol cepat untuk fokus/istirahat/panjang, sesi per siklus), Tampilan (tampil/sembunyi: mode, label, ulang, lewati, titik; gaya progres cincin/batang/tanpa; ukuran dan font angka; 6 warna aksen; kegelapan kaca), Suara (bunyi, 5 nada, jumlah ulang, notifikasi, tes), Perilaku (mulai otomatis istirahat/fokus, reset sesi, reset semua dengan konfirmasi). State di `featherpaper.pomodoro.v2` (v1 dimigrasi).
- **Host (0.6.0):** protokol alarm baru `alarm|<epoch_ms>|<bunyi 0..5>|<notif 0/1>|<ulang>|<judul>|<teks>` (`beep_code`: 1->0x40, 2->0x30, 3->0x10, 4->0x20, lainnya 0). Format lama (bunyi 0/1 tanpa ulang) tidak kompatibel.
- Preview PNG dibuat ulang (mockup PIL, bukan tangkapan layar asli).
- Pengujian: JS ketiga halaman lolos `node --check`; dirender di Chromium headless (tampilan utama, empat tab pengaturan, seret penggaris 25 -> 31 menit, timer jalan) tanpa error JS dari kode widget. Efek kaca/blur dan alarm native tetap hanya bisa diuji di Windows.

### Belum dikerjakan: sinkron Google (3)
Hanya didiskusikan, belum dibuat. Temuan:
- **Google Keep tidak punya API publik untuk akun Gmail biasa.** Keep API resmi hanya untuk Google Workspace (butuh admin domain). Jalur tidak resmi (mis. gkeepapi) rapuh dan melanggar ketentuan layanan.
- **Google Tasks** punya API resmi untuk akun biasa dan cocok untuk To-do (dua arah). Catatan bisa disinkronkan ke Google Tasks juga (judul/isi), atau ke berkas di Google Drive/Docs.
- Butuh OAuth: pengguna membuat proyek Google Cloud + OAuth client (jenis Desktop), login lewat browser sistem (WebView terpisah ditolak Google), alur loopback + PKCE. Layar persetujuan mode "Testing" membatasi 100 penguji dan token kedaluwarsa tiap 7 hari kecuali aplikasi dipublikasikan (cakupan Tasks tergolong sensitif, perlu verifikasi untuk publik).
- Implementasi kemungkinan di host Rust (butuh HTTP client baru, mis. ureq/reqwest, dan listener loopback) atau di UI utama; widget meminta sinkron lewat pesan ke host.
- Menunggu keputusan pengguna: To-do -> Google Tasks, Catatan -> Tasks atau Drive atau tetap lokal.

### Catatan lain
- Saklar di tab Widget masih mengikuti konfigurasi, bukan proses yang jalan (X pada widget tidak mematikan saklar).
- `TrySuspend` WebView2 belum dibuat.


## Pembaruan 4 Des 2026 (v0.7.0): jembatan host, Rak file, Journal
**Belum dikompilasi.** Permintaan pengguna: widget tempat memasukkan file (merapikan icon desktop) dan widget Journal. Keputusan: file **dipindahkan** ke folder Rak (desktop bersih); data Journal sebagai file Markdown per hari; tahap pertama ikon berdasarkan jenis file (ikon asli Windows via shell ditunda).

### Yang dikerjakan
- `src/widget/bridge.rs` (baru, Rust murni std + serde_json + rfd): `root()` = `%USERPROFILE%\Documents\Featherpaper` (cadangan `%APPDATA%\Featherpaper\data`); `call(req, dropped)` menangani `root, list, read, write (atomik via .tmp-fp), delete (hanya md/txt/json), mkdir, rmdir, rename, open/reveal/openDir (explorer.exe), eject (ke Desktop), search, pick (rfd), import, drop`. Semua jalur relatif dan dicek `safe_join` (tanpa `..`, absolut, drive). Sumber impor dicek `src_allowed` (ada, bukan akar drive, bukan induk folder data, bukan SystemRoot/ProgramFiles/ProgramData). Nama bentrok diberi " (2)". Pindah lintas drive: salin lalu hapus.
- `src/widget/main.rs` (0.7.0): `mod bridge;`; pesan dari halaman berawalan `b|<json>` diproses `handle_bridge` dan dibalas `PostWebMessageAsString` `{id, ok, data|error}`; op `resize` mengubah ukuran jendela (`resize_window`, MoveWindow); op `drop` membaca jalur berkas lewat `dropped_paths` (`ICoreWebView2WebMessageReceivedEventArgs2::AdditionalObjects` + `ICoreWebView2File::Path`). **Bagian ini yang paling mungkin error kompilasi** (nama tipe/metode webview2-com 0.33). Cadangan fungsional: tombol "Tambah file" memakai dialog rfd lewat op `pick` + `import`.
- `widgets/fp-glass.js`: `fp.call(op, args, files, timeoutMs)`, `fp.hasHost`; `fp-glass.css`: komponen bersama (panel, row, sw, seg, pbtn, toast, modal).
- `widgets/rak.html` (420x460): papan = subfolder `Rak/<nama>` (ditemukan lewat `list`, jadi tidak bergantung localStorage), tab papan, kotak/daftar, ukuran ikon, urutan, thumbnail gambar lewat `file:///`, klik kanan (Buka/Explorer/Ganti nama/Keluarkan), seret-lepas, pengaturan (termasuk ukuran jendela lewat `resize`). Pesan sekali tentang file dipindahkan (`cfg.noticed`).
- `widgets/journal.html` (380x500): `Journal/YYYY-MM-DD.md` dengan front matter (`date`, `mood`) + `# Judul` + isi; simpan otomatis 700 ms, kosong = file dihapus; kalender (titik = ada entri), pencarian (op `search`), mood 5 level, streak, ide menulis, pengaturan (ukuran huruf, font, awal minggu, kegelapan kaca, hapus entri).
- UI: `BUILTIN_WIDGETS` jadi 5 (todo, notes, pomodoro, rak, journal; rak dan journal disimpan di `widgets_on`); preview `rak.png`, `journal.png` (mockup PIL). Versi 0.7.0; README diperbarui.
- Pengujian: JS lolos `node --check`; Rak dan Journal diuji di Chromium headless dengan host palsu (sistem file di memori): papan (buat, ganti, hapus), tambah file lewat dialog, seret-lepas, keluarkan, simpan/muat/cari/hapus entri Journal, resize. Host asli (Rust) belum diuji.

### Belum dikerjakan / risiko
- Pemindahan file besar berjalan di thread UI host (jendela widget membeku sebentar); belum ada progres.
- Ikon asli Windows (exe/lnk) belum ada (butuh ekstraksi ikon shell di host).
- Tidak ada "Hapus ke Recycle Bin" di Rak (hanya Keluarkan ke Desktop atau hapus lewat Explorer).
- Pindah file memakai `rename`/salin: pintasan `.lnk` yang menunjuk path relatif bisa rusak kalau dipindah (jarang).
- Sinkron Google untuk To-do/Catatan masih menunggu keputusan pengguna (lihat bagian v0.6.0).


## Pembaruan 5 Des 2026 (v0.8.0): pratinjau widget langsung (bukan PNG)
**Belum dikompilasi.** Permintaan pengguna: thumbnail di kartu jangan pakai PNG, tapi widget realtime. Karena UI egui tidak bisa merender HTML, dipilih pendekatan "potret berkala": host menjalankan widget sungguhan di jendela tersembunyi, memotret ke PNG tiap 500 ms, UI memuat ulang teksturnya. (Alternatif yang ditolak: jendela anak WebView2 di atas tiap kartu: bermasalah dengan scroll/clipping dan lintas proses.)

### Yang dikerjakan
- Host (0.8.0): `featherpaper-widget.exe <nama> --preview <berkas.png>`. Mutex `Local\FeatherpaperPreview-<nama>`, judul jendela `FeatherpaperPreview-<nama>`, jendela di luar layar (kiri desktop virtual, `WS_EX_NOACTIVATE`), URL `?blur=1&preview=1`, latar WebView2 solid gelap, tanpa blur/region/hook/alarm/jembatan/penyimpanan posisi. Timer 500 ms (`TIMER_PREVIEW`): 3 tik pertama dilewati; `capture_preview()` memakai `CapturePreviewCompletedHandler::wait_for_async_operation` + `CreateStreamOnHGlobal` + `read_stream` (Stat/Seek/Read), tulis `.tmp` lalu rename (atomik). Keluar sendiri kalau berkas `alive` di folder PNG tidak diperbarui selama 8 detik (`preview_alive`). Semua pesan dari halaman diabaikan saat `PREVIEW` aktif.
- UI: `preview_dir()` = `%TEMP%\FeatherpaperPreview`; `start_preview(name)` (idempoten); `refresh_previews()` dipanggil dari `widgets_page`: tulis `alive` tiap 1 detik, jalankan pratinjau saat tab dibuka atau daftar dibaca ulang (`previews_spawned`), cek mtime PNG tiap 400 ms dan perbarui tekstur (`tex.set`), `request_repaint_after(500ms)`. Kartu menampilkan penanda "Langsung"; sebelum PNG pertama tiba: "Memuat pratinjau...". PNG statis tidak dipakai lagi (`widgets/*.png` dihapus; hapus juga yang masih ada di repo).
- `fp-glass.js`: `fp.preview`; saat `?preview=1`: kelas `fp-preview` di `<html>` (latar wallpaper contoh dari `fp-glass.css`), `Storage.setItem/removeItem/clear` dijadikan no-op (pratinjau tidak boleh menimpa data asli), `fp.post` no-op, dan `fp.call` diganti data contoh (Rak: papan Game/Kerja/Stream dan 9 item; Journal: 3 entri). To-do, Catatan, dan Pomodoro menampilkan data ASLI dari localStorage (read-only), jadi timer yang sedang berjalan terlihat berjalan di kartu.
- Pengujian: semua halaman dibuka dengan `?preview=1` di Chromium headless: tanpa error, tanpa pesan ke host, `setItem` tidak berefek, Rak/Journal tampil dengan data contoh. Pemotretan native (CapturePreview dari jendela di luar layar) belum teruji.

### Risiko / yang perlu dicek di Windows
- `CapturePreview` dari jendela di luar layar bisa menghasilkan gambar kosong kalau WebView2 menganggapnya tersembunyi/tertutup. Kalau kartu tetap "Memuat pratinjau...", cek apakah `%TEMP%\FeatherpaperPreview\<nama>.png` terbentuk. Cadangan: posisikan jendela di layar dengan `WS_EX_LAYERED` alfa mendekati 0.
- Nama tipe `CapturePreviewCompletedHandler`/`wait_for_async_operation` (dua argumen) berdasarkan pola handler lain; bisa perlu penyesuaian saat kompilasi.
- Tiap widget memakai satu proses pratinjau selama tab terbuka (RAM tambahan); jumlah widget banyak akan terasa.


## Pembaruan 5 Des 2026 (v0.9.0): Dock tahap 1 (isi file/app dengan ikon asli)
**Belum dikompilasi.** Permintaan pengguna: Dock seperti Poni yang bisa diisi file/app supaya icon desktop tidak berantakan, plus bagian taskbar; ikon tray harus seperti punya Poni (klik kiri/kanan, menu muncul di dekat kursor, kisi ikon bergaya Dock, tiga ukuran). Keluhan pada Poni: pengguna memakai Windows 10, logo Start di tengah tetapi menu Start Windows muncul di ujung kiri. Penyebab: di Windows 10 menu Start selalu terbuka dari sudut kiri bawah (tempat taskbar asli). Solusi yang dijelaskan: Menu Mulai buatan sendiri (di tengah, di atas Dock, dengan tombol "Buka Start asli") atau tombol Start di kiri.

### Rencana bertahap (disetujui pengguna, poin 3 mengikuti Poni)
1. **Dock isi file/app** (versi ini): taskbar Windows tidak disentuh.
2. **Taskbar:** aplikasi yang sedang terbuka (titik penanda, klik fokus/minimize), jam dan tanggal, Menu Mulai sendiri (tombol Windows), taskbar Windows disembunyikan (dipulihkan otomatis saat keluar atau saat Featherpaper dibuka lagi), area kerja dicadangkan (AppBar) supaya jendela tidak menutupi Dock.
3. **Ikon tray** ala Poni. Teknik yang diperkirakan di Windows 10: baca tombol `ToolbarWindow32` di `Shell_TrayWnd > TrayNotifyWnd > SysPager` (dan overflow) lewat TB_GETBUTTON + ReadProcessMemory (TRAYDATA: hwnd, uID, uCallbackMessage, hIcon), gambar ikon di Dock, teruskan klik lewat PostMessage ke callback ikon. Rapuh dan bergantung versi Windows; dikerjakan terakhir.

### Yang dikerjakan di v0.9.0
- `Cargo.toml`: versi 0.9.0, fitur `dock = ["widgets"]`. Workflow: langkah widget mencoba `--features widgets,dock` dulu; kalau gagal, error dicatat (Annotations + Summary "dengan Dock") lalu membangun ulang tanpa Dock supaya widget lain tetap terpasang.
- `src/widget/icons.rs` (hanya dengan fitur `dock`): `save_icon_png` memakai `IShellItemImageFactory` (`SHCreateItemFromParsingName`, `GetImage` SIIGBF_ICONONLY|BIGGERSIZEOK) -> HBITMAP -> `GetDIBits` 32bpp -> RGBA (heuristik premultiplied, alfa nol semua = buram) -> PNG via crate `image`. Risiko: tanda panah overlay pada ikon `.lnk`; kalau muncul, selesaikan target pintasan via `IShellLinkW` dan ambil ikon target.
- `src/widget/bridge.rs`: izin `ALLOW_LAUNCH` (dari meta `fp-perm="launch"`, hanya mode normal, bukan pratinjau). Perintah baru: `launch` (explorer.exe, hanya berkas yang ada atau http/https), `revealAbs`, `openWidget` (menjalankan widget lain dari exe yang sama), `desktop` (Desktop pengguna/OneDrive/umum), `apps` (pintasan Start Menu, rekursif kedalaman 4), `icon` (cache PNG di `Dokumen\Featherpaper\Dock\icons`, kunci FNV dari jalur+ukuran+mtime), `dropPaths` (jalur berkas yang diseret tanpa memindahkan, plus penanda `desktop`).
- `src/widget/main.rs` (0.9.0): `place_window` (menggantikan `resize_window`; `place` = `bottom-center`/`center`, `margin`), `show_menu` (menu popup native via `TrackPopupMenu`, op `menu`, hanya dengan izin launch), meta `fp-topmost` (HWND_TOPMOST; `update_cover` menyembunyikan jendela saat monitor tertutup fullscreen), `fp-anchor`, `fp-margin`.
- `widgets/dock.html` (420x92, anchor bottom-center, topmost, glass): data di `Dock/dock.json` (`items` [{p,n}] + `cfg` {size, zoom, tint, margin, moveDesktop}); ikon lewat op `icon` (huruf berwarna sebagai cadangan); klik = `launch`; seret = urutkan; klik kanan = menu native; efek membesar; seret file = `dropPaths`, item dari Desktop dipindahkan lewat `import` ke `Dock/Berkas` (kalau `moveDesktop`); polling `Dock/dock.json` tiap 1,5 detik untuk perubahan dari jendela pengelola; jendela diubah ukuran sesuai jumlah ikon.
- `widgets/dock-manager.html` (460x580, anchor center): tab Isi (tambah file via `pick`, situs, urut, ganti nama, hapus), Aplikasi (Start Menu + pencarian, ikon dimuat malas), Desktop (pilih item, "Pindahkan ke Dock"), Tampilan (slider ukuran, zoom, jarak bawah, kegelapan kaca, saklar pindahkan-dari-Desktop). Semua perubahan memakai baca-ubah-tulis `dock.json`.
- UI: `BUILTIN_WIDGETS` jadi 6 (ditambah `dock`; `dock-manager` tidak tampil di galeri). `fp-glass.js` mode pratinjau: data contoh Dock.
- Pengujian: JS lolos `node --check`; Dock dan pengelola diuji di Chromium headless dengan host palsu (muat, ikon cadangan, efek membesar, launch, seret-lepas dari Desktop, hapus lewat menu, urut ulang dengan seret, tab Aplikasi/Desktop/Isi/Tampilan) tanpa error. Bagian native (ikon shell, menu, topmost, anchor, deteksi fullscreen) belum teruji di Windows.

### Belum dikerjakan / risiko
- Auto-hide Dock, posisi kiri/kanan, kelompok/tumpukan folder, ikon "sedang berjalan": menunggu tahap 2.
- `launch` lewat `explorer.exe <jalur>`: pintasan dengan argumen khusus atau yang butuh "Run as administrator" tidak otomatis admin.
- Tanda panah pintasan di ikon (lihat di atas); ikon aplikasi UWP/Store dari Start Menu bisa kembali ke ikon umum.
- Dock selalu di atas jendela lain (HWND_TOPMOST): bisa menutupi bagian bawah aplikasi sampai tahap 2 (AppBar).


## Pembaruan 5 Des 2026 (v1.0.0): ikon asli di Rak, Rak mini, salinan widget, perbaikan bug "widget muncul lagi"
**Belum dikompilasi.** Masukan pengguna: (1) ikon di Rak harus sesuai aplikasinya (sebelumnya mirip ikon cmd, itu ikon per jenis buatan sendiri), (2) tetap ada Rak yang sekarang, ditambah Rak lain yang **kecil secara bawaan dan saat diklik menampilkan app yang dimasukkan**, dan Rak tidak hanya satu, (3) bug: widget yang sudah ditutup muncul lagi setiap tab Widget dibuka, padahal saklar mati.

### Diagnosis bug (3)
- Dugaan kuat: tab Widget menjalankan pratinjau lewat `featherpaper-widget.exe <nama> --preview <png>`. Host versi lama (sebelum 0.8) tidak mengenal `--preview`, mengabaikan argumen, dan membuka widget NORMAL yang kelihatan. Kalau build widget terbaru gagal (exe lama tertinggal di folder instalasi), efeknya persis seperti laporan.
- Perbaikan: urutan argumen diubah menjadi `featherpaper-widget.exe --preview <nama> <png>`; host lama membaca "--preview" sebagai nama widget, tidak menemukan `widgets\--preview.html`, lalu keluar tanpa jendela. Host baru (1.0.0) menangani urutan baru.
- Masalah terkait: menutup widget lewat tombol X tidak mematikan saklar (konfigurasi tetap "nyala", jadi widget hidup lagi saat Windows start). Sekarang host menulis `%APPDATA%\Featherpaper\widgets\run\<nama>.closed` saat pengguna menekan X (`write_closed_marker`), dan UI memeriksa folder itu tiap 1,5 detik, serta saat `--autostart` sebelum menjalankan widget (`sync_closed_widgets`), lalu mematikan saklarnya.
- Kalau bug masih ada setelah memasang v1.0.0, cek apakah `featherpaper-widget.exe` benar-benar hasil build terbaru (lihat Summary run: "Error build widget").

### Yang dikerjakan
- Ikon asli: `widgets/fp-rak.js` memakai op `icon` (izin `launch`; Rak sekarang berisi `<meta name="fp-perm" content="launch">`), dimuat bergiliran (4 sekaligus) dengan cadangan ikon per jenis; gambar tetap thumbnail langsung. Butuh build dengan fitur `dock` (kalau gagal terbuild, cadangan ikon per jenis dipakai).
- Logika Rak dipindah ke `widgets/fp-rak.js` + `fp-rak.css`, dipakai `rak.html` (mode `full`) dan `rak-mini.html` (mode `mini`, `<body data-mode="mini">`). Mini: tile 96x112 (mosaik 4 ikon, badge jumlah, nama), klik = buka (`resize` dengan `place:"expand"`), tutup otomatis saat jendela kehilangan fokus / Esc / setelah membuka item (`collapse`), tile bisa digeser (gerak > 6 px mengirim `drag`), file bisa diseret ke tile.
- Salinan widget: meta `fp-multi="1"`; nama salinan `<dasar>~<nomor>` (mis. `rak~2`); host memisahkan dasar dan salinan (`split_name`), mengambil HTML/meta dari dasar, memakai nama penuh untuk mutex/judul jendela/berkas posisi, dan menambahkan `?inst=<nomor>` ke URL; halaman membaca `fp.inst`; data Rak per salinan di `Dokumen\Featherpaper\Rak-<n>` atau `RakMini-<n>` (tanpa salinan: `Rak` dan `RakMini`). UI: `Config.widget_instances`, `scan_widgets(instances)` menyisipkan salinan setelah widget dasar, tombol "+ Salinan" di kartu dasar dan "Hapus salinan" di kartu salinan (pratinjau memakai gambar widget dasar).
- Host (1.0.0): `place_window` mode 3 (`expand`: simpan posisi tile di `SAVED_POS`, geser panel supaya muat di area kerja monitor) dan mode 4 (`collapse`: kembali ke posisi tile); `save_pos` menyimpan posisi tile asli saat panel sedang terbuka.
- `BUILTIN_WIDGETS` jadi 7 (ditambah `rak-mini`). Pratinjau: data contoh Rak dipakai bersama oleh Rak, Rak mini, dan salinannya.
- Pengujian: JS lolos `node --check`; Rak mini diuji dengan host palsu (muncul terkunci kecil, klik membesar dengan `place:"expand"`, buka item menutup dengan `place:"collapse"`, folder `RakMini-2`, label "Rak mini 2", badge); semua halaman widget diuji di mode pratinjau tanpa error. Bagian native (expand/collapse posisi, penanda ditutup, ikon asli) belum teruji di Windows.

### Belum dikerjakan / risiko
- Ikon `.lnk` bisa memakai tanda panah pintasan; ikon aplikasi Store bisa umum (lihat catatan Dock).
- Salinan hanya untuk widget bawaan yang bertanda `fp-multi` (Rak dan Rak mini); widget lain belum.
- Blur (kaca) pada jendela yang membesar/mengecil mengikuti ukuran jendela baru (region dihitung ulang di WM_SIZE).


## Pembaruan 7 Des 2026 (v1.1.0): perbaikan Rak dan Rak mini (10 masukan)
**Belum dikompilasi.** Build 1.0.0 sempat gagal dua kali: (a) `self.save()` di dalam `update` memanggil `eframe::App::save` (diganti `save_config(&self.cfg)`), (b) `CreateStreamOnHGlobal` tidak ada di `Win32::System::Com` (diganti `SHCreateMemStream(None)` dari `Win32::UI::Shell`). Kedua perbaikan itu sudah ada di berkas yang dikirim bersama versi ini; kompilasi tahap berikutnya (borrow checker dll.) masih belum terbukti.

### Masukan pengguna dan penyelesaiannya
1. **Ganti nama Rak:** kolom "Nama rak" di Pengaturan, klik kanan judul rak (menu native), dan klik kanan tile Rak mini.
2. **Tile Rak mini = satu gambar:** 8 gambar bawaan (`MGLYPH`) + 6 warna, atau unggah sendiri (`pick` dengan `filter:"image"`, lalu op baru `copy` ke `<DATA>/_icon.<ext>`); gambar unggahan yang gagal dimuat kembali ke gambar bawaan (`mountTileImage`).
3. **Urutan item bisa digeser** (urutan manual di `.order.json` per papan, urutan bawaan sekarang Manual) dan **bilah gulir isi rak disembunyikan** (`scrollbar-width: none`, roda mouse tetap bekerja).
4. **Penutupan Rak mini lebih cepat:** jeda 250 ms dan cek `hasFocus` dihapus; menutup langsung saat `blur`. (Kalau masih terasa lambat, langkah berikut: host mengirim peristiwa WM_ACTIVATE ke halaman.)
5. **Kolom:** isi rak memakai kolom tetap (3-6, bawaan 4) lewat `--cols`; galeri di tab Widget (egui) 5 kolom di jendela lebar (>= 900 px) dan 4 kolom di jendela sempit.
6. **Tile Rak mini persegi 1:1:** 72/88/112 px (`TILES`), `resize` dengan `w == h`; meta `fp-size` 88x88.
7. **Tab papan dan tombol "+" dihapus**: tab hanya tampil kalau ada >= 2 papan; papan baru/ganti nama/hapus/pilih papan aktif ada di Pengaturan. Pengaturan memakai `draft` dan baru berlaku setelah **Terapkan** (panel menutup); **Batal** membuang. Operasi papan (buat/ganti nama/hapus) langsung berlaku karena menyentuh berkas.
8. **Tombol "Tambah file" dihapus** (memasukkan file hanya lewat seret-lepas).
9. **Seret item keluar dari rak = keluarkan item** (pointer capture; lepas di luar jendela memanggil `eject` ke Desktop). Gambar ikon di dalam rak tidak lagi bisa diseret sebagai berkas gambar (`draggable=false`, `dragstart` dicegah, `pointer-events: none` pada `<img>`).
10. **Gembok** di sebelah ikon pengaturan: tersembunyi (`opacity: 0`) sampai kursor di atasnya; terkunci = posisi tidak bisa digeser (`fp.bind` memeriksa `body.locked`; tile mini juga), tombol X dan pengaturan disembunyikan (`visibility: hidden` supaya posisi gembok tetap). Rak mini terkunci punya gembok di pojok kanan atas tile (juga tersembunyi sampai kursor di sana).

### Perubahan berkas
`widgets/fp-rak.js` (ditulis ulang), `fp-rak.css`, `rak.html`, `rak-mini.html`, `fp-glass.js` (drag header menghormati kunci), `src/widget/bridge.rs` (op `copy`, `pick` dengan `filter`/`single`), `src/ui/main.rs` (kolom galeri, perbaikan `save`), `src/widget/main.rs` (perbaikan `SHCreateMemStream`), `Cargo.toml` 1.1.0.

### Pengujian
JS lolos `node --check`; Rak penuh dan Rak mini diuji di Chromium headless dengan host palsu: tab/+/tombol tambah file tidak ada, bilah gulir tidak ada, geser item menyimpan `.order.json`, seret ke luar memicu `eject`, gembok tersembunyi lalu muncul saat hover dan menyembunyikan X/pengaturan saat terkunci, Pengaturan baru berlaku setelah Terapkan (dan Batal membuang), tile Rak mini 88x88 dengan satu gambar, klik membuka (`expand`), Esc menutup (`collapse`), unggah gambar memanggil `copy`. Bagian native (dialog gambar, `copy`, penempatan expand/collapse) belum teruji di Windows.

### Belum dikerjakan / risiko
- Seret keluar hanya mengeluarkan ke Desktop (tidak menjatuhkan ke folder tujuan lain); seret ke jendela aplikasi lain tidak dikenali.
- Setelah dikunci, item masih bisa diatur urutannya dan dihapus lewat klik kanan (kunci hanya untuk posisi dan tombol X/pengaturan).


## Pembaruan 7 Des 2026 (v1.1.1): Rak mini tanpa kaca saat kecil, tanpa notifikasi saat kecil
Masukan: (1) saat mode mini kecil, hilangkan border dan efek kaca; (2) notifikasi di tengah tile saat memasukkan app mengganggu.
- Efek kaca berasal dari blur tingkat jendela (`SetWindowCompositionAttribute`), jadi CSS saja tidak cukup. Host: `set_blur(hwnd, on)` (state 3 = nyala, 0 = ACCENT_DISABLED), op bridge `blur` `{on}` (tanpa izin khusus), dibatasi `BLUR_ALLOWED` (widget kaca, blur tidak dimatikan di Pengaturan, bukan pratinjau). `fp-rak.js` memanggil `blur:false` saat mulai/mengecil dan `blur:true` saat membuka. CSS: `.wrap.collapsed` transparan tanpa bingkai (`.wrap.collapsed.drag` tetap menyorot saat file diseret), nama tile diberi `text-shadow` supaya terbaca di wallpaper terang, gambar tile membesar sedikit saat hover.
- Notifikasi: `toast()` tidak melakukan apa pun saat Rak mini kecil, `.toast` disembunyikan lewat CSS; gantinya `pulse()` (animasi membesar bila berhasil, bergetar bila gagal). Pesan perkenalan "file dipindahkan dari lokasi lamanya" tidak ditandai sudah tampil (`cfg.noticed`) sampai rak dibuka.
- Risiko: pada Windows 10 efek blur yang dimatikan lewat accent state 0 belum teruji di PC pengguna; kalau ada sisa persegi gelap, ganti ke DWM `DwmEnableBlurBehindWindow` atau sembunyikan region jendela di sekitar gambar.


## Pembaruan 9 Des 2026 (v1.1.2): tile tidak hitam, tanpa animasi gerak, gambar tajam, Dock = pengganti taskbar
**Belum dikompilasi/diuji (tidak ada toolchain Rust di chat).** Workflow kini mencoba tiga kali: `widgets,dock,taskbar` -> `widgets,dock` -> `widgets`, jadi error di modul taskbar tidak menghilangkan Dock.
Catatan istilah: "item" dari pengguna = HITAM (bukan "item" dalam arti benda). Catatan lama "item-item di Dock" salah tafsir.

### Masukan pengguna dan penyelesaiannya
1. **Kotak hitam di sekitar tile Rak mini** (bug v1.1.1): `set_blur(off)` memakai accent state 0 (ACCENT_DISABLED), jendela jadi buram dan latar WebView2 bening tampil hitam. Sekarang state 2 (TRANSPARENTGRADIENT), flags 2, warna `0x01000000`: tetap komposisi alfa, tanpa blur. Juga dipakai untuk widget kaca saat blur dimatikan di Pengaturan. Risiko: belum teruji di Windows 10 build 19045; kalau masih ada sisa hitam, coba `DwmExtendFrameIntoClientArea` margin -1 atau `DwmEnableBlurBehindWindow` dengan region kosong.
2. **Hover tile menggerakkan logo**: dihapus. Hover = `brightness(1.12)`; umpan balik memasukkan file = cincin `box-shadow` (logo tidak bergerak/membesar).
3. **Tutup rak tanpa animasi**: kelas `snap` (`fp-rak.js`) mematikan semua transisi/animasi 500 ms saat `expand`/`collapse`.
4. **Gambar pecah**: (a) thumbnail wallpaper memakai `thumbnail(320,180)` (aliasing, kecil) -> `resize` Lanczos3 maks 640x360, nama berkas `<hash>-v2.png` (thumbnail lama dibuat ulang; berkas lama bisa dihapus manual di `%APPDATA%\Featherpaper\thumbs`); (b) logo title bar: PNG 256 px digambar 24 pt tanpa mipmap -> `decode_icon_small` (Lanczos 96 px); (c) potret pratinjau widget dikecilkan ke 360 px lebar (Triangle) sebelum jadi tekstur; (d) ikon shell diminta 256 px (sebelumnya 128 / s*2). Kalau masih ada yang pecah, minta pengguna menyebut layar/bagian yang tepat (skala layar? Dock? kartu?).
5. **Dock = pengganti taskbar** (tahap 2 dari rencana v0.9.0): `src/widget/taskbar.rs` (fitur `taskbar`): op `winlist` (EnumWindows ala aturan taskbar, exe pemilik, cocok dengan item Dock lewat target .lnk/IShellLinkW), `winact` (toggle/focus), `winclose`, `startmenu` (tombol Win), `taskbar` (auto-hide + sembunyikan Shell_TrayWnd, keadaan semula di `%APPDATA%\Featherpaper\taskbar-state.txt`), `reserve` (AppBar bawah). `dock.html`: titik = terbuka, garis pendek = aktif, app terbuka yang belum disematkan muncul setelah pemisah (menu klik kanan: Sematkan ke Dock), klik berulang berpindah antar jendela, tombol Menu Start di kiri saat taskbar diganti. `dock-manager.html` Tampilan: saklar `showRunning` (bawaan nyala), `hideTaskbar` (bawaan MATI), `reserve` (bawaan nyala).
   - Pemulihan taskbar: saat jendela Dock ditutup (`WM_DESTROY` -> `taskbar::cleanup`), saat `hideTaskbar` dimatikan, saat UI mematikan paksa Dock (`featherpaper-widget.exe --restore-taskbar`), dan manual lewat perintah itu.
   - `DOCK_FULL`: saat taskbar diganti, "bottom-center" memakai `rcMonitor` (bukan `rcWork`, yang sudah berkurang karena AppBar).
   - Keterbatasan: app UWP/Store memakai ikon ApplicationFrameHost (umum) dan pin .lnk Store tidak cocok; tidak ada tray ikon, jam, atau pratinjau jendela; Menu Start Windows 10 tetap terbuka dari kiri bawah.
   - Pengujian: JS lolos `node --check`; `dock.html` diuji di Chromium headless dengan host palsu (pin aktif, app tak tersemat, pemisah, tombol Start, op `taskbar`/`reserve`/`winlist` terpanggil, tanpa error JS). Kode Rust belum dikompilasi.


### Putaran 2 (9 Des 2026, masih v1.1.2): Widget tanpa preview, FAB tambah rak, Rak mini, pintasan
Belum dikompilasi. Workflow kini mencoba 4 kombinasi fitur: `widgets,dock,taskbar,lnk` -> `widgets,dock,lnk` -> `widgets,dock` -> `widgets`.
1. **Halaman Widget (UI)**: pratinjau langsung dihapus (tidak ada lagi proses `--preview`; `start_preview`/`refresh_previews` dibiarkan `#[allow(dead_code)]`). Kartu jadi kotak 132 px: kotak ikon, nama, jenis (Rak / Rak mini / Bawaan), deskripsi, saklar. **Nama rak = nama buatan pengguna**: `fp-rak.js` menulis `<folder data>\.label.txt` (`syncLabel`, dipanggil saat nama berubah dan saat start); UI membacanya tiap 1 detik (`read_rak_label`, `rak_data_dir`: rak~2 -> Rak-2, rak-mini -> RakMini). Tombol "+ Salinan" dihapus; **FAB di kanan bawah** (`wg_fab`) membuka menu Tambah Rak / Tambah Rak mini (memakai `add_widget_instance`, datanya kosong dan terpisah). Rak tambahan punya "Hapus rak".
2. **Rak mini kedip saat dibuka**: urutan lama (isi diganti dulu, jendela diubah ukurannya belakangan) memperlihatkan layout yang salah satu-dua frame. Sekarang `swapOn()` menyembunyikan isi (kelas `swap`, `opacity:0`), jendela di-resize, baru blur/isi diganti, lalu `swapOff()`. Sama untuk menutup.
3. **Rak mini dibuka lalu digeser, ditutup**: tile sekarang muncul di tempat baru. `EXP_POS` (posisi jendela setelah membesar) vs posisi sekarang = selisih geser; `tile_pos()` = posisi tile semula + selisih; dijepit ke area kerja monitor. `save_pos` memakai `tile_pos` juga.
4. **Ganti nama item .lnk/.url**: kotak dialog menampilkan nama tanpa ekstensi; ekstensi asli selalu ditambahkan kembali (sebelumnya menghapus `.lnk` membuat berkas tanpa ekstensi yang tampak kosong).
5. **Aplikasi masuk rak = pintasan**: `do_import` (bridge.rs) membuat `<nama>.lnk` untuk `.exe` lewat `src/widget/lnk.rs` (IShellLinkW + IPersistFile, fitur `lnk`), file asli tidak dipindahkan (boleh dari Program Files). Kalau gagal atau fitur `lnk` tidak ikut terbuild: jatuh ke cara lama (pindah). File lain (dokumen, gambar, folder, pintasan .lnk dari Desktop) tetap dipindahkan. Dock tidak berubah.
