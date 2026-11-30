# Handoff: Featherpaper (live wallpaper Windows yang sangat ringan)

## Tujuan
Bikin app mirip Lively Wallpaper tapi jauh lebih ringan (CPU/RAM/GPU idle sekecil mungkin).
Platform: Windows. Core: Rust (dipilih karena paling ringan saat jalan, aman memori, dan API Windows mudah lewat crate `windows`).
Nama app: **Featherpaper**. Versi awal: 0.0.1, tag rilis `beta-v0.0.1`.

## Keputusan yang sudah diambil
- Fokus awal: video, GIF, gambar. Web wallpaper, shader, dan fitur interaktif ditunda (sumber beban terbesar).
- Engine wallpaper terpisah dari UI, supaya UI bisa ditutup tanpa memengaruhi wallpaper.
- Wallpaper ditempel di belakang ikon desktop (trik WorkerW), satu jendela per monitor.
- Pause otomatis berbasis event Windows (SetWinEventHook), bukan polling terus-menerus.
- Fullscreen exclusive dan borderless diperlakukan sama: pause kalau ada jendela yang menutupi seluruh monitor (toleransi 2 px), dicek per monitor.
- Default pause per monitor; opsi `--pause-all` untuk pause semua monitor.
- Jendela yang diabaikan saat deteksi: Progman, WorkerW, Shell_TrayWnd, Shell_SecondaryTrayWnd, jendela wallpaper sendiri, CEF-OSC-WIDGET, jendela cloaked, dan overlay click-through.

## Kondisi sekarang
- Prototipe Rust sudah ditulis (`featherpaper-repo.zip`): `Cargo.toml`, `src/main.rs`, `.gitignore`, `README.md`, `.github/workflows/release.yml`.
- Video diputar oleh **mpv.exe sebagai proses terpisah per monitor** (`--wid` ke jendela wallpaper, hardware decoding, kontrol pause lewat named pipe). Ini jalan pintas sementara untuk memvalidasi bagian Windows-nya, dan lebih berat dari target akhir.
- **Kode belum pernah dikompilasi atau dites** (sandbox tanpa Rust dan bukan Windows). Kemungkinan ada error kompilasi kecil karena beda versi crate `windows` (dipatok 0.58).
- Rilis lewat GitHub Actions di runner Windows: build, download mpv terbaru dari shinchiro/mpv-winbuild-cmake (pola `mpv-x86_64-2*.7z`), kemas zip, buat **pre-release**. Trigger: push tag `beta-v*` atau tombol manual "Run workflow". Pakai GitHub Desktop.
- Rencana build pertama: lewat tombol manual (tag baru dibuat kalau build sukses, jadi tidak ada tag yang perlu dibersihkan kalau gagal).

## Desain UI (dari Google Stitch, sudah ada)
- Tema gelap, aksen coral/pink ("Warm Sunset Mica"), layar library, settings, dan menu tray. Ikon: bulu putih dengan sudut kertas terlipat.
- Catatan: thumbnail kosong dan angka CPU/RAM di mockup hanyalah contoh AI, bukan hasil ukur. Versi di mockup tidak konsisten (v1.4, v1.4.2).
- Ikon perlu dicek terbaca di 16x16 dan 32x32, background harus transparan, dan perlu dikonversi ke `.ico`.
- Fitur mockup yang terlalu berat untuk tahap awal: tab Interactive/shader, Export Diagnostic Log, Frametime Jitter, hotkey global.
- UI jangan dibuat di atas WebView/Chromium (bertentangan dengan tujuan ringan); sebaiknya native atau sangat minimal.

## Yang belum diketahui / belum dites
1. Apakah build di GitHub Actions sukses (kalau gagal: lihat log tab Actions, kirim ke chat).
2. Apakah video benar-benar muncul di belakang ikon (terutama Windows 11 24H2, susunan Progman/WorkerW berbeda).
3. Apakah pause/resume bekerja: game fullscreen, alt-tab, minimize, dua monitor.
4. Angka asli CPU/RAM/GPU di Task Manager untuk `featherpaper.exe` dan `mpv.exe`, saat jalan dan saat pause.
5. Apakah nama aset mpv di workflow masih cocok.

## Keterbatasan prototipe yang diketahui
- mpv per monitor menambah RAM; nanti diganti decoder di dalam proses (libmpv in-process atau Media Foundation).
- Kalau Featherpaper di-kill paksa, `mpv.exe` bisa tersisa (solusi: Job Object dengan KILL_ON_JOB_CLOSE).
- Colok/cabut monitor atau ganti resolusi belum ditangani.
- Taskbar auto-hide membuat app yang di-maximize dianggap fullscreen (wallpaper pause, wajar).
- Overlay tertentu bisa menyebabkan pause salah; tambahkan ke daftar abaikan kalau ketemu.
- Belum ada batas FPS, UI, tray, library, atau pengaturan.

## Langkah berikutnya (urutan usulan)
1. Jalankan workflow, perbaiki error kompilasi dari log.
2. Tes di PC: tampilan, pause/resume, lalu ukur Task Manager.
3. Dari angka asli, putuskan seberapa cepat mpv diganti decoder in-process.
4. Tambah: tray minimal, batas FPS, penanganan monitor berubah, Job Object.
5. Baru UI ringan (library, settings) berdasarkan desain Stitch, dipangkas ke fitur inti.
6. Kemas ikon `.ico` yang benar.

## Konteks tambahan
Ide asalnya: launcher game ala LaunchBox dengan fitur "game booster". Kesimpulan di awal: booster umumnya oversold, launcher harus ringan dan fitur boost opt-in dan transparan. Ide itu terpisah dari Featherpaper tapi bisa nyambung nanti (wallpaper yang pause otomatis saat game jalan).
