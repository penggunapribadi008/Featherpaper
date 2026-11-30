# Featherpaper

Live wallpaper untuk Windows yang dibuat seringan mungkin.

**Status: prototipe (beta).**

## Pasang

Unduh `Featherpaper-Setup-<versi>.exe` dari halaman Releases lalu jalankan. Default terpasang di
`C:\Program Files (x86)\Featherpaper`. Uninstall lewat Settings > Apps seperti biasa.

## Pakai

1. Buka **Featherpaper** dari Start Menu.
2. Seret file video/GIF/gambar ke jendela (atau klik *+ Tambah wallpaper*).
3. Di kartu wallpaper, klik **D1 / D2** untuk memilih monitornya (urut dari kiri ke kanan), lalu **Terapkan**.
4. Menutup jendela tidak menghentikan wallpaper. Klik **Hentikan** untuk mematikannya, atau klik kanan ikon Featherpaper di tray (pojok kanan bawah) lalu pilih Keluar. Menu tray juga punya Pause wallpaper dan Buka Featherpaper.

Pengaturan (halaman Settings):
- Pause semua monitor saat ada fullscreen (default: hanya monitor yang tertutup).
- Hemat RAM: tutup pemutar saat pause lebih dari 10 detik.
- Jalan otomatis saat Windows start.

Konfigurasi disimpan di `%APPDATA%\Featherpaper\config.json`.

## Cara kerja

- `featherpaper.exe` (engine): satu jendela wallpaper per monitor, ditempel di belakang ikon desktop; video diputar loop oleh mpv dengan hardware decoding; pause otomatis saat ada jendela yang menutupi seluruh monitor. Proses mpv ikut berhenti kalau engine berhenti (Job Object).
- `featherpaper-ui.exe` (aplikasi): library dan pengaturan. Hanya mengatur konfigurasi lalu menjalankan engine.

## Build

Otomatis oleh GitHub Actions (`.github/workflows/release.yml`) saat tag `beta-v*` di-push atau lewat Run workflow. Hasilnya installer `.exe` (Inno Setup, skrip di `installer/`).
Build lokal: `cargo build --release`.
