# Featherpaper 1.2.4 — stabilitas Dock dan kunci posisi

- Dock dan panel Dock selalu tanpa native blur; warna kaca/tint dan kontrol kepekatan tetap berfungsi. Tidak ada jendela atau capture wallpaper tambahan.
- Windows 10: native blur sengaja dinonaktifkan pada widget biasa karena accent blur sebelumnya masih terlihat di luar sudut. Kaca transparan memakai tint yang lebih pekat; ini bukan live desktop blur. Windows 11 mempertahankan jalur native widget sebelumnya (belum diverifikasi visual).
- Native region pada permukaan tanpa blur diberi kelonggaran 4 CSS px pada radius agar kurva antialias HTML tidak terpotong region GDI. Dock menggunakan cache region berdasarkan ukuran, posisi relatif panel, dan DPI; frame request yang sudah usang dilewati. Tidak mereset komposisi pada klik Dock. Animasi frame Dock dibatasi 240 ms; panel dan Rak mengikuti pengaturan durasi. Popup fade saja. Penutupan popup memakai native outside-click, bukan kehilangan fokus saat resize.
- Gembok per instance pada Jam, Catatan, Todo, Pomodoro, Journal, Pengelola Dock; Rak dan Rak mini menggunakan pengaturan gembok masing-masing yang sudah ada. Kunci hanya posisi, bukan tombol atau pengaturan. Dock utama sudah ditambatkan ke monitor dan tidak dapat digeser bebas. Posisi terkunci juga dicek di host native. Status disimpan di localStorage per widget/instance.
- Perbaikan taskbar dan rak mini sebelumnya dipertahankan. Tidak mengubah data pengguna.

## Update
Tutup semua widget/Featherpaper sebelum mengganti file. Ekstrak patch ke root source yang berisi Cargo.toml, pilih replace all, build Release dengan fitur yang sama seperti sebelumnya, dan pastikan file widgets terbaru ikut disalin ke direktori runtime. Full Source sudah mencakup patch sebelumnya.

## Pemeriksaan
Node --check lulus 10 script; simulasi JS lulus untuk kunci posisi, penyimpanan per instance, tombol tutup, dan penggabungan frame Dock. Rust/Windows build dan pengujian visual atau performa di Windows 10/11 belum dilakukan. Kaca transparan dan kualitas edge bergantung pada WebView2/DWM; tidak ada klaim pengujian visual.
