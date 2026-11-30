# Handoff: Featherpaper (live wallpaper Windows yang sangat ringan)

Terakhir diperbarui: 30 Nov 2026. Status: **v0.1.1 sudah berhasil dibuild dan lolos uji dasar di PC pengguna (installer, UI, tray, pause per monitor); v0.1.2 ditulis, belum diuji** (disusun tanpa toolchain Windows). Langkah pertama: push, jalankan GitHub Actions, perbaiki error kompilasi kalau ada (kode UI memakai eframe/egui 0.29, rfd 0.15, winreg 0.52, windows 0.58). UI memakai title bar buatan sendiri (minimize/maximize/tutup digambar di egui, `with_decorations(false)`); kalau tepi jendela tidak bisa di-resize, tambahkan ViewportCommand::BeginResize.

## Yang baru di v0.1.3 (hanya UI, belum diuji)
- Perapihan UI mengikuti Stitch: grid kartu library yang melebar sesuai jendela (thumbnail 16:9, lencana "Display N", info "MP4 · 48 MB", tombol D1/D2/Semua/Hapus dalam satu baris), halaman Displays dengan preview per monitor, Settings dengan saklar geser dan kelompok kartu, sidebar dengan penanda aktif di kiri dan kartu status engine. Nama file dibersihkan dari emoji/simbol yang tidak ada di font. Warna pilihan dibuat lembut (marun), koral hanya untuk aksi utama.
- Bug sebelumnya: tombol di kartu tersusun vertikal karena `horizontal_wrapped` bersarang di dalam `horizontal_wrapped`.

## Yang baru di v0.1.2
- UI single-instance (mutex `Local\FeatherpaperUiSingleton`; instance kedua memunculkan jendela lama). Jendela tray engine diberi judul `FeatherpaperTray` supaya tidak tertukar saat FindWindow.
- Engine memasang ulang ikon tray saat Explorer restart (pesan TaskbarCreated).
- UI: kartu wallpaper menandai "File tidak ditemukan"; Terapkan memperingatkan monitor yang filenya hilang dan membaca ulang jumlah monitor.
- Sisa: batas FPS, hotkey, tab Interactive, audio, update otomatis, ukur RAM/CPU vs Lively, pemutar in-process pengganti mpv.

## Yang baru di v0.1.1
- Engine: ikon tray (klik kanan: Buka Featherpaper / Pause wallpaper / Keluar; klik dua kali = buka UI) lewat jendela tersembunyi `FeatherpaperTray`; berhenti rapi saat menerima WM_CLOSE (taskkill tanpa /F). Ukuran monitor dibaca ulang tiap siklus: game exclusive fullscreen yang ganti resolusi kini terdeteksi; colok/cabut monitor atau ganti resolusi permanen (tanpa jendela penutup, 2 siklus berturut-turut) membuat engine memulai ulang dirinya dengan argumen yang sama.
- UI: thumbnail asli (frame pada 10% video lewat `mpv --vo=image`, disimpan 320x180 di `%APPDATA%\Featherpaper\thumbs`), Hentikan memakai taskkill rapi dulu lalu /F.
- Sengaja tidak dikerjakan: batas FPS (`--vf=fps` bisa memaksa hardware decoding turun ke software), telemetry CPU/RAM di UI, font Plus Jakarta Sans (tidak ada akses unduh), hotkey global, tab Interactive. UI belum single-instance (tray "Buka" bisa membuka jendela kedua).

## Yang ada di v0.1.0
- Installer Inno Setup (`installer/featherpaper.iss`), default `{commonpf32}\Featherpaper` = `C:\Program Files (x86)\Featherpaper`, butuh admin. Tugas opsional: ikon desktop, autostart. Hasil rilis hanya `Featherpaper-Setup-<versi>.exe` (tidak ada zip portabel lagi).
- Dua exe: `featherpaper.exe` (engine, console subsystem, dijalankan UI tanpa jendela) dan `featherpaper-ui.exe` (UI egui native, tema Warm Sunset Mica). Ikon (`assets/featherpaper.ico`, `icon-256.png`) dari desain Stitch, ditanam lewat `build.rs` (winresource).
- Engine: satu wallpaper per monitor (argumen posisi, `-` = kosong), `--image-display-duration=inf` untuk gambar, Job Object (mpv ikut mati kalau engine di-kill), `--free-on-pause`, opsi mpv dipangkas, log pause memakai monitor yang benar.
- UI: halaman Library (seret-lepas/Tambah, assign D1/D2/Semua, Hapus), Displays (pilih per monitor), Settings (pause-all, free-on-pause, autostart). Tombol Terapkan/Hentikan menjalankan/mematikan engine lewat taskkill. Konfigurasi di `%APPDATA%\Featherpaper\config.json`. `featherpaper-ui.exe --autostart` hanya menyalakan engine lalu keluar (dipakai entri Run registry).
- Belum ada: thumbnail asli (kartu pakai placeholder berwarna), tray icon, font Plus Jakarta Sans, telemetry CPU/RAM, hotkey, tab Interactive/shader, deteksi colok/cabut monitor, perbaikan celah exclusive fullscreen, batas FPS. Urutan monitor = kiri ke kanan (bukan monitor utama Windows).
- Setelah installer terbukti jalan: ukur ulang RAM/CPU, bandingkan dengan Lively Wallpaper (belum pernah diukur).

## Tujuan
App mirip Lively Wallpaper tapi jauh lebih ringan. Platform Windows, core Rust (crate `windows`). Nama: Featherpaper. Repo GitHub privat; pengguna memakai GitHub Desktop. Uji: Windows 10 (19045), 2 monitor 1920x1080. Bahasa: Indonesia.

## Keputusan yang masih berlaku
- Fokus video/GIF/gambar; web wallpaper, shader, interaktif ditunda.
- Engine terpisah dari UI; wallpaper ditempel di belakang ikon (WorkerW), satu jendela per monitor; pause berbasis event (SetWinEventHook); fullscreen dan borderless diperlakukan sama; default pause per monitor.
- UI tidak boleh di atas WebView/Chromium. Desain acuan: zip Stitch dari pengguna (Library, Settings, tray menu, DESIGN.md). Fitur mockup yang terlalu berat ditunda.
- Tag rilis `beta-vX.x.x` otomatis dari `version` di `Cargo.toml`.

## Hasil uji v0.0.1 (Task Manager, 2 monitor)
GIF kecil: engine ~0,7 MB, tiap mpv ~70 MB. Video 1080p60: engine ~0,7 MB, tiap mpv ~77 MB (GPU ~4%), CPU 0. Total ~154 MB.

## Masalah yang diketahui
1. Exclusive fullscreen yang mengganti resolusi bisa lolos dari deteksi (ukuran monitor dibaca sekali saat start).
2. Colok/cabut monitor dan ganti resolusi belum ditangani (UI juga hanya menghitung monitor saat dibuka).
3. mpv per monitor ~77 MB RAM; kalau masih terlalu besar, ganti ke libmpv in-process atau Media Foundation + D3D11 (pekerjaan terbesar).
4. Taskbar auto-hide membuat app maximize dianggap fullscreen. Overlay tertentu bisa menyebabkan pause salah (tambah ke IGNORED_CLASSES).
5. GIF tanpa hardware decoding; sarankan konversi ke mp4/webm.
6. Penghentian engine lewat taskkill (kasar tapi cukup berkat Job Object).

## Rencana berikut
1. Verifikasi build + installer di PC pengguna, perbaiki bug.
2. Tray icon, thumbnail (mis. screenshot frame lewat mpv), batas FPS, penanganan monitor berubah.
3. Ukur RAM/CPU vs Lively; pertimbangkan pemutar in-process.
