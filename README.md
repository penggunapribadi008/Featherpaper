# Featherpaper

Live wallpaper untuk Windows yang dibuat seringan mungkin.

**Status: prototipe (beta).**

## Pasang

Unduh `Featherpaper-Setup-<versi>.exe` dari halaman Releases lalu jalankan. Default terpasang di
`C:\Program Files (x86)\Featherpaper`. Uninstall lewat Settings > Apps seperti biasa.

## Pakai

1. Buka **Featherpaper** dari Start Menu.
2. Seret file video/GIF/gambar ke jendela (atau klik *Tambah Wallpaper*).
3. Arahkan kursor ke kartu wallpaper, lalu klik **D1 / D2** (monitor, urut dari kiri ke kanan) atau **Semua**. Wallpaper langsung diterapkan.
4. Bar player di bawah: ganti wallpaper sebelumnya/berikutnya untuk monitor terpilih, hentikan/jalankan engine, atur volume.
5. Tandai wallpaper favorit dengan ikon hati; lihat semuanya di halaman **Favorites**. Pakai chip filter (Video/GIF/Gambar) dan kotak pencarian untuk menyaring.
6. Menutup jendela tidak menghentikan wallpaper. Hentikan lewat tombol di bar player, atau klik kanan ikon Featherpaper di tray lalu pilih Keluar. Menu tray juga punya Pause wallpaper dan Buka Featherpaper.

Halaman **Settings** (perubahan engine berlaku setelah klik *Terapkan*):
- Mode skala: Isi (dipotong), Utuh (ada bingkai), Regang.
- Hemat RAM: tutup pemutar saat pause lebih dari 10 detik.
- Volume suara (senyap secara bawaan; suara hanya keluar dari monitor pertama).
- Pause semua monitor saat ada fullscreen (default: hanya monitor yang tertutup).
- Pause saat laptop memakai baterai.
- Jalan otomatis saat Windows start.

Konfigurasi disimpan di `%APPDATA%\Featherpaper\config.json`.

### Font (opsional)

UI memakai Segoe UI bawaan Windows. Untuk tampilan persis desain, taruh `PlusJakartaSans-Regular.ttf` dan `PlusJakartaSans-SemiBold.ttf` (versi static, bukan variable) di folder `assets/fonts/` repo; workflow akan menyalinnya ke folder `fonts` di samping exe.

## Cara kerja

- `featherpaper.exe` (engine): satu jendela wallpaper per monitor, ditempel di belakang ikon desktop; video diputar loop oleh mpv dengan hardware decoding; pause otomatis saat ada jendela yang menutupi seluruh monitor. Proses mpv ikut berhenti kalau engine berhenti (Job Object).
- `featherpaper-ui.exe` (aplikasi): library dan pengaturan. Hanya mengatur konfigurasi lalu menjalankan engine.

## Build

Otomatis oleh GitHub Actions (`.github/workflows/release.yml`) saat tag `beta-v*` di-push atau lewat Run workflow. Hasilnya installer `.exe` (Inno Setup, skrip di `installer/`).
Build lokal: `cargo build --release`.
