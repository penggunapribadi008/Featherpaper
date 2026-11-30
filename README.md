# Featherpaper

Live wallpaper untuk Windows yang dibuat seringan mungkin.

**Status: prototipe (beta).**

## Pakai

Seret file video (mp4/webm) ke `featherpaper.exe`, atau jalankan:

```
featherpaper.exe C:\path\video.mp4
```

Opsi:
- `--pause-all` : pause semua monitor kalau ada jendela fullscreen (default: pause per monitor)
- `--free-on-pause` : tutup proses mpv kalau pause lebih dari 10 detik (RAM dibebaskan, ~70 MB per monitor), dijalankan lagi saat resume. Konsekuensi: jeda sekitar sedetik dan video mulai dari awal.
- `--mpv <path>` : pakai mpv.exe dari lokasi lain

Tekan Ctrl+C di jendela console untuk keluar.

## Cara kerja

- Satu jendela wallpaper per monitor, ditempel di belakang ikon desktop.
- Video diputar loop oleh mpv dengan hardware decoding.
- Wallpaper pause otomatis kalau ada jendela yang menutupi seluruh monitor (fullscreen / borderless).

## Build

Dibuat otomatis oleh GitHub Actions (`.github/workflows/release.yml`) saat tag `beta-v*` di-push.
Build lokal: `cargo build --release`.
