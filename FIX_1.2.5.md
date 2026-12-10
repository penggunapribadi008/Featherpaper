# Featherpaper 1.2.5 — rounded host backdrop (Windows 10/11)

- Dock dan popup dalam HWND Dock tetap tint-only; tidak ada perubahan pada logika frame/auto-hide/taskbar dari 1.2.4.
- Widget kaca biasa, termasuk Kelola Dock (jendela terpisah), mengaktifkan ulang blur pada Windows 10 1809+ dan Windows 11 jika opsi Blur pada widget kaca aktif.
- Mengganti accent blur seluruh HWND (state 3/4) dengan Windows.UI.Composition HostBackdropBrush. SpriteVisual pada DesktopWindowTarget HWND yang sama menggunakan CompositionRoundedRectangleGeometry dan GeometricClip. Radius mengikuti CSS dan DPI. Tidak membuat HWND tambahan, mengambil screenshot, atau menggunakan CSS blur palsu.
- Windows 10 menggunakan accent state 5 untuk mengizinkan host backdrop sampling; Windows 11 DWMWA_USE_HOSTBACKDROPBRUSH. API state 5 tidak terdokumentasi resmi. Jika inisialisasi gagal, gunakan tint transparan, set parameter halaman blur=0, dan catat error. Tidak kembali ke blur persegi state 3/4.
- Bentuk GDI diberi kelonggaran 4 CSS px; geometri GPU dan CSS membentuk tepi antialias. Cache ukuran/visibilitas untuk tidak membangun ulang brush saat bergerak. Pause hanya menyembunyikan sprite selama drag/resize; resume memperbarui ukuran lalu menampilkan sprite. Tingkat blur host dikendalikan compositor Windows, bukan radius Gaussian yang dapat diatur bebas.
- Rak mini mempertahankan perilaku custom image tanpa blur saat collapsed, dan blur pada panel expanded. Gembok posisi dan fungsi lain dari v1.2.4 tidak diubah.

## Update
Tutup semua proses Featherpaper, ekstrak patch ke root source, timpa file, build Release dengan fitur yang sama. Aktifkan Blur pada widget kaca di Pengaturan dan jalankan ulang widget. Windows 10: aktifkan Transparency effects. Periksa `%APPDATA%\Featherpaper\widgets\error.log` jika blur tidak muncul.

## Status pemeriksaan
Kode menggunakan API windows-rs 0.58 (versi dependency project). Pemeriksaan statis dan integritas arsip dilakukan. Tidak ada toolchain Rust/Windows di lingkungan ini: belum compile atau runtime-test. Perlu uji langsung Windows 10/11, terutama kompatibilitas WebView2, dukungan HostBackdropBrush, efek transparansi di tepi, dan performa drag. Ini adalah source patch eksperimental, bukan installer atau klaim perbaikan visual yang terverifikasi.
