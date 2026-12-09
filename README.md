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

Buka tab **Widget**: setiap widget punya kartu dengan preview. Nyalakan atau matikan dengan saklarnya; posisi widget diingat. Bawaan (semuanya berlatar kaca): To-do, Catatan cepat, Pomodoro, **Rak file**, **Journal**, dan **Dock**.

**Menambah widget sendiri:** klik **Tambah widget** (pilih satu file `.html`) atau **Dari folder** (folder berisi `index.html` dan aset lain). Widget disalin ke `%APPDATA%\Featherpaper\widgets\user` sehingga tidak hilang saat update. Widget buatan sendiri bisa dihapus dari kartunya. Tombol **Buka folder widget** membuka folder itu. Pratinjau di kartu tidak memakai gambar: ia dipotret langsung dari widget aslinya (lihat di bawah).

Tanda di dalam file widget (tag `<meta>` di `<head>`):

| Meta | Fungsi |
|---|---|
| `fp-title` | Judul di kartu |
| `fp-desc` | Deskripsi singkat di kartu |
| `fp-size` | Ukuran jendela, misalnya `320x400` |
| `fp-glass` | Isi `1` untuk jendela kaca (latar transparan dengan blur) |
| `fp-perm` | `launch` memberi izin membuka program/berkas di mana saja, mengambil ikon asli, membaca Desktop dan Start Menu, serta menu klik kanan native (hanya untuk widget yang kamu percaya) |
| `fp-multi` | `1` agar kartu widget punya tombol "+ Salinan" (nama salinan `<widget>~<nomor>`, halaman membaca `fp.inst`) |
| `fp-topmost` | `1` agar jendela selalu di atas (disembunyikan saat ada aplikasi fullscreen) |
| `fp-anchor` | `bottom-center` atau `center` untuk menempatkan jendela otomatis; `fp-margin` = jarak dari bawah (px) |

Halaman widget bisa memanggil `window.chrome.webview.postMessage("drag")` (geser jendela) dan `"close"` (tutup). Untuk timer, kirim `"alarm|<epoch_ms>|<bunyi 0..5>|<notifikasi 0/1>|<ulang 1..10>|<judul>|<teks>"` supaya bunyi (0 = mati; 1 info, 2 peringatan, 3 kesalahan, 4 tanya, 5 standar) dan notifikasi muncul dari proses widget walau tampilannya sedang berhenti; `"alarm|clear"` membatalkan.

**Rak file:** merapikan icon desktop. Seret file, pintasan, atau folder dari desktop ke Rak: isinya **dipindahkan** ke folder `Dokumen\Featherpaper\Rak\<papan>`, jadi desktopmu bersih. Ikon tiap item adalah **ikon asli aplikasi/file** dari Windows (butuh build dengan fitur Dock; kalau tidak tersedia dipakai ikon sederhana per jenis), gambar tampil sebagai thumbnail. Isi rak tampil dalam kolom tetap (3 sampai 6, bawaan 4) tanpa bilah gulir. **Geser item untuk mengatur urutan** (urutan disimpan di `.order.json` pada folder papan); **seret item ke luar jendela rak untuk mengeluarkannya** ke Desktop. Klik kanan item: Buka, Tampilkan di Explorer, Ganti nama, Keluarkan ke Desktop. Klik kanan judul rak: **Ganti nama rak** dan Kunci posisi. **Gembok** di sebelah ikon pengaturan (tersembunyi sampai kursor berada di ikonnya) mengunci posisi rak dan menyembunyikan tombol X dan pengaturan; buka kunci dulu untuk memakainya lagi. Pengaturan (ikon slider) dikerjakan di salinan sementara dan baru berlaku setelah menekan **Terapkan** (panel menutup sendiri; **Batal** membuang perubahan): nama rak, papan (baru, ganti nama, hapus, pilih papan aktif), bentuk kotak atau daftar, jumlah kolom, ukuran ikon, tampil nama, urutan (Manual, Nama, Jenis, Terbaru), ukuran jendela, dan kegelapan kaca. Tab papan hanya muncul kalau ada lebih dari satu papan.

**Rak mini dan salinan Rak:** *Rak mini* adalah rak yang **kecil secara bawaan**: sebuah **tile persegi (1:1)** di desktop dengan **satu gambar**. Gambarnya bisa dipilih dari delapan gambar bawaan (dengan enam warna) atau **diunggah sendiri** (Pengaturan > Gambar tile, atau klik kanan tile > Ganti gambar; ukuran tile kecil, sedang, atau besar; nama di tile bisa disembunyikan). Klik tile untuk membuka panel isinya; klik di luar, tekan Esc, atau buka satu item untuk menutupnya lagi dengan cepat (bisa diatur). Saat kecil, tile **tanpa efek kaca dan tanpa bingkai** (hanya gambar dan nama, di atas wallpaper); efek kaca kembali saat rak dibuka. Memasukkan file ke tile yang sedang kecil tidak memunculkan teks pemberitahuan, hanya animasi halus pada gambar. Klik kanan tile: Ganti nama, Ganti gambar, Pakai gambar bawaan, Kunci posisi. Tile bisa digeser (kecuali terkunci), dan file bisa diseret langsung ke tile. Panel membesar ke arah yang muat di layar dan kembali ke posisi semula saat menutup. Di tab Widget, kartu Rak dan Rak mini punya tombol **"+ Salinan"** untuk membuat rak tambahan (Rak 2, Rak 3, ...); tiap salinan punya folder, papan, dan pengaturan sendiri. Menghapus salinan tidak menghapus isi foldernya. Galeri di tab Widget memakai 5 kolom (4 kolom di jendela sempit).

**Journal:** satu entri per hari dengan judul, isi, dan suasana hati, kalender dengan titik di hari yang ada entrinya, pencarian di semua entri, hitungan entri dan hari beruntun, serta ide menulis. Tiap hari disimpan sebagai file Markdown di `Dokumen\Featherpaper\Journal\TAHUN-BULAN-HARI.md` (disimpan otomatis), jadi bisa dibuka dan dicadangkan dengan alat lain.

**Jembatan ke program widget** (untuk widget buatan sendiri; file bernama fp-glass.js menyediakannya): `fp.call(op, args)` mengembalikan Promise. Jalur selalu relatif terhadap `Dokumen\Featherpaper`. Perintah: `root`, `list`, `read`, `write`, `delete` (hanya .md/.txt/.json), `mkdir`, `rmdir` (folder kosong), `rename`, `open`, `reveal`, `openDir`, `eject` (kembalikan ke Desktop); `pick` menerima `filter:"image"` dan `single:true`; dengan izin `launch`: `launch`, `revealAbs`, `copy` (salin berkas dari jalur absolut ke folder data), `openWidget`, `desktop`, `apps`, `icon`, `dropPaths`, `menu`; `resize` menerima `place` (`bottom-center`/`center`) dan `margin`, `search`, `pick` (dialog pilih berkas), `import` (pindahkan berkas ke folder), `drop` (kirim `dataTransfer.files`), `resize` (ubah ukuran jendela).

**Dock:** bar kaca di tengah bawah layar (di atas taskbar) berisi aplikasi, file, folder, dan situs favoritmu dengan **ikon asli Windows**. Klik untuk membuka, seret untuk mengurutkan, klik kanan untuk Buka, Tampilkan lokasi, Hapus dari Dock, atau Pindah. Seret aplikasi atau file ke Dock untuk menambahkannya; item yang berasal dari **Desktop dipindahkan** ke `Dokumen\Featherpaper\Dock\Berkas` supaya icon desktopmu bersih (bisa dimatikan). Efek membesar saat kursor lewat. Dock bersembunyi sendiri saat ada aplikasi fullscreen. Tombol "+" (atau klik kanan > Kelola Dock) membuka jendela **Kelola Dock**: isi Dock (urutkan, ganti nama, hapus, tambah situs), **Aplikasi** terpasang dari Start Menu (dengan pencarian), **Desktop** (pilih item yang mau dirapikan), dan **Tampilan** (ukuran ikon, efek membesar, jarak dari bawah, kegelapan kaca). Daftar disimpan di `Dokumen\Featherpaper\Dock\dock.json`. **Pengganti taskbar (v1.1.2):** Dock menampilkan **aplikasi yang sedang terbuka** (titik di bawah ikon; garis pendek = jendela aktif). Klik untuk menampilkan, klik lagi untuk meminimalkan; kalau satu aplikasi punya beberapa jendela, klik berulang berpindah antar jendela. Aplikasi terbuka yang belum ada di Dock muncul setelah garis pemisah (klik kanan > Sematkan ke Dock). Di Kelola Dock > Tampilan: *Ganti taskbar Windows* (menyembunyikan taskbar asli, tombol Menu Start muncul di kiri Dock; **bawaan mati**) dan *Sisakan ruang untuk Dock* (jendela yang di-maximize berhenti di atas Dock). Taskbar asli kembali otomatis saat Dock ditutup. Kalau taskbar tetap hilang: jalankan `featherpaper-widget.exe --restore-taskbar` atau mulai ulang Windows Explorer. Belum ada: ikon tray, jam, pratinjau jendela.

**Pratinjau langsung:** saat tab Widget terbuka, tiap widget dijalankan sungguhan di jendela tersembunyi dan dipotret sekitar dua kali per detik, jadi kartu menampilkan widget yang bergerak (timer berjalan, jam berubah) tanpa gambar statis. Pratinjau hanya menampilkan: tidak menulis data, tidak membunyikan alarm, dan Rak serta Journal memakai data contoh. Widget buatan sendiri dapat mengenali mode ini lewat `fp.preview` (atau `?preview=1` di alamat halaman) dan otomatis memakai latar contoh dari `fp-glass.css`. Proses pratinjau berhenti sendiri beberapa detik setelah tab Widget ditinggalkan. Selama tab terbuka, pratinjau memakai tambahan RAM sekitar satu WebView2 per widget.

Widget bawaan memakai `fp-glass.css` dan `fp-glass.js` (gaya kaca, geser, tutup, kegelapan kaca). Widget buatan sendiri boleh menyalin kedua berkas itu ke foldernya dan memakainya dengan `<link rel="stylesheet" href="fp-glass.css">` dan `<script src="fp-glass.js"></script>` (gunakan "Dari folder").

- **Kaca:** blur Windows bisa dimatikan di Pengaturan (menghemat GPU).
- **Tertutup fullscreen:** kalau game fullscreen/borderless/exclusive menutupi monitor tempat widget berada, tampilan widget dimatikan sampai kamu kembali ke desktop.
- **Pomodoro:** tampilan ringkas; roda gigi membuka pengaturan solid dengan empat tab (Waktu, Tampilan, Suara, Perilaku): penggaris geser untuk memilih menit, paket waktu siap pakai, memilih elemen yang tampil, gaya progres, ukuran dan font angka, warna aksen, kegelapan kaca, pilihan nada dan jumlah ulang, serta mulai otomatis. Waktu dihitung dari jam selesai yang pasti, jadi tetap akurat walau widget tertutup. Di game exclusive fullscreen notifikasi bisa tertahan sampai kamu keluar dari game, tapi bunyi tetap terdengar.

### Font (opsional)

UI memakai Segoe UI bawaan Windows. Untuk tampilan persis desain, taruh `PlusJakartaSans-Regular.ttf` dan `PlusJakartaSans-SemiBold.ttf` (versi static, bukan variable) di folder `assets/fonts/` repo; workflow akan menyalinnya ke folder `fonts` di samping exe.

## Cara kerja

- `featherpaper.exe` (engine): satu jendela wallpaper per monitor, ditempel di belakang ikon desktop; video diputar loop oleh mpv dengan hardware decoding; pause otomatis saat ada jendela yang menutupi seluruh monitor. Proses mpv ikut berhenti kalau engine berhenti (Job Object).
- `featherpaper-ui.exe` (aplikasi): library dan pengaturan. Hanya mengatur konfigurasi lalu menjalankan engine.

## Build

Otomatis oleh GitHub Actions (`.github/workflows/release.yml`) saat tag `beta-v*` di-push atau lewat Run workflow. Hasilnya installer `.exe` (Inno Setup, skrip di `installer/`).
Build lokal: `cargo build --release`.
