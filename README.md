# Featherpaper

Live wallpaper untuk Windows yang dibuat seringan mungkin.

**Status: prototipe (beta).**

## Pasang

Unduh `Featherpaper-Setup-<versi>.exe` dari halaman Releases lalu jalankan. Default terpasang di
`C:\Program Files (x86)\Featherpaper`. Uninstall lewat Settings > Apps seperti biasa.

## Pakai

1. Buka **Featherpaper** dari Start Menu.
2. Tambah wallpaper: seret file video/GIF/gambar ke jendela, atau klik tombol **+** di kanan bawah. File otomatis disalin ke `%APPDATA%\Featherpaper\library`, jadi file aslinya boleh dihapus.
3. Klik kartu (atau tombol ▶) untuk **melihat preview** beberapa detik di kartunya. Ini belum menerapkan wallpaper.
4. Untuk menerapkan, klik tombol **✓** di kartu (atau menu **...** untuk memilih monitor tertentu). Wallpaper langsung diterapkan.
5. Diagram monitor di kiri bawah kartu mengikuti susunan dan orientasi monitor aslimu; monitor hijau = memakai wallpaper itu.
6. Tombol **Hentikan** di sidebar menghentikan wallpaper. Menutup jendela tidak menghentikan wallpaper. Klik kanan ikon di tray lalu **Keluar** juga bisa.

Halaman **Pengaturan** (perubahan engine berlaku setelah klik *Terapkan*):
- Skala: Isi (dipotong), Ukur (ada bingkai), Rangkap (diregang).
- Volume suara (senyap secara bawaan; suara hanya keluar dari monitor pertama).
- Pause semua monitor saat ada fullscreen (default: hanya monitor yang tertutup).
- Pause saat laptop memakai baterai.
- Pause saat layar mati (monitor tidur).
- Pause saat Windows dikunci (Win+L).
- Wallpaper web: pilih file `.html` (atau `index.html`) di Library seperti memilih video. Dimainkan lewat WebView2, ikut pause saat tertutup jendela lain. Folder HTML dibaca langsung dari lokasi aslinya (tidak disalin).
- Batas FPS: Asli / 60 / 30 / 15 (menghemat GPU).
- Hemat RAM: tutup pemutar saat pause lama.
- Jalan otomatis saat Windows start.

Konfigurasi disimpan di `%APPDATA%\Featherpaper\config.json`.

### Widget desktop

Aktifkan di **Pengaturan > Widget**: To-do, Catatan cepat, dan **Pomodoro (kaca)**. Widget berupa jendela kecil yang bisa digeser lewat bagian atasnya; posisinya diingat.

- **Kaca:** widget bertanda `<meta name="fp-glass" content="1">` memakai latar transparan dengan blur Windows. Blur bisa dimatikan di Pengaturan (menghemat GPU); tingkat kegelapan kaca diatur di pengaturan widgetnya sendiri (ikon roda gigi).
- **Tertutup fullscreen:** kalau game fullscreen/borderless/exclusive menutupi monitor tempat widget berada, tampilan widget dimatikan sampai kamu kembali ke desktop.
- **Pomodoro:** waktu dihitung dari jam selesai yang pasti, jadi tetap akurat walau widget tertutup. Bunyi dan notifikasi saat selesai dipegang oleh proses widget, jadi tetap muncul. Di game exclusive fullscreen notifikasi bisa tertahan sampai kamu keluar dari game, tapi bunyi tetap terdengar. Ada tombol "Tes bunyi dan notifikasi" di pengaturan widget.

### Font (opsional)

UI memakai Segoe UI bawaan Windows. Untuk tampilan persis desain, taruh `PlusJakartaSans-Regular.ttf` dan `PlusJakartaSans-SemiBold.ttf` (versi static, bukan variable) di folder `assets/fonts/` repo; workflow akan menyalinnya ke folder `fonts` di samping exe.

## Cara kerja

- `featherpaper.exe` (engine): satu jendela wallpaper per monitor, ditempel di belakang ikon desktop; video diputar loop oleh mpv dengan hardware decoding; pause otomatis saat ada jendela yang menutupi seluruh monitor. Proses mpv ikut berhenti kalau engine berhenti (Job Object).
- `featherpaper-ui.exe` (aplikasi): library dan pengaturan. Hanya mengatur konfigurasi lalu menjalankan engine.

## Build

Otomatis oleh GitHub Actions (`.github/workflows/release.yml`) saat tag `beta-v*` di-push atau lewat Run workflow. Hasilnya installer `.exe` (Inno Setup, skrip di `installer/`).
Build lokal: `cargo build --release`.
