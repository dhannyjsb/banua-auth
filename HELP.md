# Panduan Banua Authenticator

Banua Authenticator menyimpan akun verifikasi dua langkah (2FA) di komputer Anda dan membuat kode OTP-nya tanpa internet. Kode ini dipakai saat login ke layanan seperti GitHub atau Google, setelah password.

> Gambar di panduan ini memakai data contoh. Versi aplikasi saat ini masih versi pengembangan, jadi simpan selalu authenticator lama dan kode pemulihan dari tiap layanan.

Aplikasi ini satu file, `banua-authenticator.exe`, tanpa installer. Simpan di folder tetap, lalu jalankan.

## Daftar isi

1. [Membuat vault](#1-membuat-vault)
2. [Membuka dan mengunci](#2-membuka-dan-mengunci)
3. [Menambah akun](#3-menambah-akun)
4. [Memakai kode](#4-memakai-kode)
5. [Mengubah dan menghapus akun](#5-mengubah-dan-menghapus-akun)
6. [Quick Authenticator](#6-quick-authenticator)
7. [Pengaturan](#7-pengaturan)
8. [Backup dan restore](#8-backup-dan-restore)
9. [Tray Windows](#9-tray-windows)
10. [Masalah yang sering muncul](#10-masalah-yang-sering-muncul)

## 1. Membuat vault

<img src="docs/help/setup.png" width="360" alt="Layar Create your vault">

Vault adalah brankas terenkripsi tempat akun Anda disimpan. Layar ini muncul saat aplikasi pertama kali dibuka.

| Pilihan | Kegunaan |
| --- | --- |
| **Use a master password** aktif | Vault hanya terbuka dengan password buatan Anda (minimal 12 karakter). Disarankan. |
| **Use a master password** nonaktif | Vault terbuka lewat akun Windows yang sedang login. Siapa pun yang memakai sesi Windows Anda bisa membukanya. |
| Ikon mata | Menampilkan atau menyembunyikan password yang diketik. |

**Penting:** password tidak bisa dipulihkan. Perlindungan hanya bisa diganti ke PIN (lihat [PIN](#pin)).

## 2. Membuka dan mengunci

<img src="docs/help/unlock.png" width="360" alt="Layar Vault locked">

Ketik master password, lalu klik **Unlock vault**.

Vault terkunci otomatis ketika:

- jendela diminimize,
- Windows dikunci atau komputer masuk mode tidur,
- tidak ada aktivitas selama 5 menit,
- aplikasi ditutup.

Untuk mengunci sendiri, klik ikon **gembok** di kanan atas.

## 3. Menambah akun

Setelah vault baru dibuat, daftar akun masih kosong. Klik **Add** atau **Import or enter key**.

<img src="docs/help/empty.png" width="360" alt="Daftar akun yang masih kosong">

### Lewat QR code atau URI

<img src="docs/help/add.png" width="360" alt="Tambah akun lewat QR atau URI">

| Tombol | Kegunaan |
| --- | --- |
| **Scan with camera** | Membaca QR lewat webcam. Tunjukkan QR ke kamera, terbaca otomatis. Keempat pojok QR dan tepi putihnya harus terlihat; kalau tidak terbaca, jauhkan HP. Tidak ada foto yang disimpan. |
| **QR image** | Membaca QR dari file PNG atau JPEG (maksimal 10 MiB dan 4096 piksel per sisi). |
| **Read from clipboard** | Membaca gambar QR yang sudah disalin, misalnya hasil screenshot. |
| **Authenticator URI** lalu **Read URI** | Membaca teks yang diawali `otpauth://` atau tautan ekspor Google Authenticator. |

Pindah dari Google Authenticator: di HP, pilih **Transfer accounts → Export accounts**, lalu baca setiap QR satu per satu. Semua bagian harus terbaca sebelum bisa diimpor.

### Ketik manual

<img src="docs/help/manual.png" width="360" alt="Form Manual key">

Pakai cara ini jika layanan memberi kunci berupa teks.

| Kolom | Isi |
| --- | --- |
| **Issuer** | Nama layanan, misalnya GitHub. Boleh kosong. |
| **Account name** | Email atau username Anda. Wajib. |
| **Base32 secret key** | Kunci dari layanan. Wajib dan rahasia. |
| **Type** | **TOTP** (kode berganti menurut waktu) atau **HOTP** (kode berganti saat Anda minta). |
| **Algorithm**, **Digits** | Biasanya SHA1 dan 6 digit. Ikuti petunjuk layanan. |
| **Period** / **Starting counter** | Lama berlaku kode TOTP (biasanya 30 detik), atau angka awal HOTP. |

### Memeriksa sebelum menyimpan

<img src="docs/help/import-preview.png" width="360" alt="Import preview">

Tidak ada akun yang tersimpan sebelum Anda menyetujuinya. Akun dengan kunci yang sama ditandai **Duplicate key** dan dilewati. Klik **Import** untuk menyimpan atau **Cancel** untuk membatalkan.

## 4. Memakai kode

<img src="docs/help/accounts.png" width="360" alt="Daftar akun dengan kode OTP">

| Bagian | Kegunaan |
| --- | --- |
| Angka kode atau ikon salin | Klik untuk menyalin. Tempel di halaman login. Clipboard dibersihkan otomatis setelah 15 detik (bisa diubah). |
| Angka detik dan garis waktu | Sisa waktu sebelum kode TOTP berganti. Berubah warna saat tinggal 5 detik. |
| **Next** | Khusus HOTP. Klik sekali setelah kode dipakai untuk membuat kode berikutnya. |
| Bintang | Menandai akun favorit. |
| Pensil | Mengubah akun. |
| Ikon mata | Menyembunyikan atau menampilkan semua kode, berguna saat berbagi layar. |
| **Search accounts** | Mencari nama, layanan, atau kategori. Pintasan: `Ctrl+F`. |
| **All**, **Favorites**, kategori | Menyaring: semua, favorit, atau kategori tertentu. |
| **Add** | Menambah akun. |

## 5. Mengubah dan menghapus akun

<img src="docs/help/edit.png" width="360" alt="Edit account">

- **Issuer**, **Name**, **Category**: label akun. Kategori yang diisi akan muncul di saringan daftar.
- **Custom icon**: emoji atau inisial pengganti huruf depan.
- **Save changes**: menyimpan perubahan.
- **Move up** / **Move down**: mengatur urutan akun.
- **Delete account**: menghapus akun. Perlu konfirmasi **Permanently delete account**.

**Sebelum menghapus,** pastikan Anda punya cara lain untuk login ke layanan itu. Menghapus kunci bisa membuat Anda terkunci dari akun.

## 6. Quick Authenticator

<img src="docs/help/quick.png" width="360" alt="Popup Quick Authenticator">

Jendela kecil untuk mengambil kode tanpa membuka aplikasi utama. Tekan `Ctrl+Shift+O` dari mana saja, atau pilih **Quick Authenticator** dari menu tray.

1. Ketik untuk mencari. Favorit muncul paling atas.
2. Pilih dengan tombol panah atas dan bawah.
3. Tekan `Enter` atau klik untuk menyalin. Jendela langsung tertutup.

`Esc` atau klik di luar jendela juga menutupnya. Jika vault terkunci, password diminta dulu. Tombol **Next** untuk HOTP hanya ada di jendela utama.

## 7. Pengaturan

Klik ikon **pengaturan** di kanan atas.

<img src="docs/help/settings.png" width="360" alt="Settings">

| Pengaturan | Kegunaan |
| --- | --- |
| **Backup & restore** | Mencadangkan atau memulihkan akun. |
| **Appearance** | Tema **System**, **Light**, atau **Dark**. Kembali ke System setelah vault dikunci. |
| **Clear clipboard** | Berapa lama kode yang disalin tetap ada: 5 sampai 120 detik. |
| **Start with Windows (in the tray)** | Menjalankan aplikasi di tray saat login Windows. Jika file aplikasi dipindahkan, aktifkan ulang pengaturan ini. |
| **Send anonymous usage and crash reports** | Di kartu **Updates**. Mati secara default. Jika diaktifkan, aplikasi mengirim ID acak, versi aplikasi, versi Windows, dan lokasi crash. Data akun tidak pernah dikirim. Hanya muncul jika build menyertakan server telemetri. |
| **Quick Authenticator** | Mengganti pintasan keyboard. Pilih kombinasi dan huruf, lalu **Apply**. |

## 8. Backup dan restore

Gunakan fitur ini sebelum pindah komputer atau instal ulang Windows. Menyalin file database saja tidak cukup karena terikat pada akun Windows lama.

### Backup

<img src="docs/help/backup.png" width="360" alt="Backup">

1. Buka **Settings → Backup & restore → Backup**.
2. Pilih akun yang ikut disimpan. Awalnya semua akun terpilih; gunakan **All** atau **None** untuk memilih cepat.
3. Isi password atau PIN vault kamu, lalu buat password backup minimal 12 karakter dan ulangi.
4. Klik **Choose where to save** dan beri nama file baru. File lama tidak akan ditimpa.
5. Salin file `.banuaauth` ke luar komputer, misalnya flashdisk.

Untuk **berbagi akun ke orang lain**, pilih hanya akun yang ingin dibagikan, kirim file-nya (misalnya lewat email), lalu beri tahu password-nya lewat jalur lain, misalnya telepon. Penerima memakai **Restore**. Setelah dibagikan, kalian berdua memegang secret yang sama; untuk mencabut akses, reset 2FA di layanan terkait.

Password backup **tidak bisa direset**. Simpan terpisah dari file-nya.

### QR code ke aplikasi lain

Untuk memindahkan akun ke Google Authenticator, Microsoft Authenticator atau aplikasi authenticator lain:

1. Buka **Settings → Backup & restore → QR code**.
2. Pilih akun yang ingin dipindahkan, isi password atau PIN vault, lalu klik **Show QR codes**.
3. Scan QR di layar dengan aplikasi tujuan. Klik **Next** untuk akun berikutnya.
4. Klik **Done** setelah selesai. QR juga tertutup sendiri saat pindah layar atau vault terkunci.

Siapa pun yang melihat QR ini bisa menyalin akunnya, jadi jangan tampilkan di dekat orang lain. Selama QR tampil, jendela Banua tidak ikut terekam screenshot atau berbagi layar.

Password atau PIN vault diminta lagi supaya orang lain tidak bisa mengambil akun saat komputer ditinggal dalam keadaan terbuka. Vault yang dilindungi akun Windows tidak punya password, jadi langkah ini dilewati.

### Restore

<img src="docs/help/restore.png" width="360" alt="Restore">

1. Di komputer baru, jalankan `banua-authenticator.exe` dan buat vault.
2. Buka **Settings → Backup & restore → Restore**.
3. Masukkan password backup, lalu klik **Choose backup and preview** dan pilih file.

<img src="docs/help/restore-preview.png" width="360" alt="Restore preview">

4. Periksa daftar akun, lalu klik **Restore**. Akun yang sudah ada tidak berubah dan yang sama dilewati.
5. Coba beberapa kode sebelum menghapus authenticator lama.

Untuk akun HOTP, angka counter mengikuti saat backup dibuat. Jika kode ditolak, sinkronkan ulang di layanan terkait.

### Sinkron Google (opsional)

Akun yang sama bisa muncul di beberapa PC. Vault dienkripsi dengan password sinkron sebelum diunggah ke folder tersembunyi di Google Drive Anda.

1. Di PC pertama, buka **Settings → Google sync**, buat password sinkron (minimal 12 karakter), lalu klik **Sign in with Google** dan setujui di browser.
2. Di PC lain, jalankan aplikasi, buat vault, lalu masuk dengan akun Google dan password sinkron yang sama.

Sinkron berjalan setelah vault dibuka dan setelah ada perubahan. Tambah, edit, dan hapus ikut tersinkron, urutan akun tidak. **Disconnect** hanya memutus PC itu; file di Drive tetap ada.

Simpan kode pemulihan Gmail di luar aplikasi ini. Jika kode 2FA Gmail hanya ada di Banua, Anda bisa terkunci dari keduanya.

### PIN

Di **Settings → Unlock with a PIN**, buat PIN 6 sampai 12 angka. PIN hanya berlaku di PC itu dan menggantikan master password. Setelah 5 kali salah, hanya bisa dicoba sekali per menit. PIN lebih lemah daripada password panjang: orang yang menguasai akun Windows Anda masih bisa menebaknya di luar aplikasi.

## 9. Tray Windows

| Tindakan | Hasil |
| --- | --- |
| Minimize atau Close jendela | Aplikasi bersembunyi di tray dan vault terkunci. Untuk keluar sepenuhnya, pilih **Exit** di menu tray. |
| Klik kiri ikon tray | Membuka jendela utama. |
| Klik kanan ikon tray | Menu **Open Banua Authenticator**, **Quick Authenticator**, **Exit**. |
| Tombol tutup (X) | Aplikasi keluar sepenuhnya. |

## 10. Masalah yang sering muncul

| Masalah | Solusi |
| --- | --- |
| Kamera tidak terbuka | Izinkan di **Windows Settings → Privacy & security → Camera**, tutup aplikasi lain yang memakai kamera, atau pakai **QR image**. |
| Kode ditolak layanan | Sinkronkan jam Windows (**Settings → Time & language → Date & time → Sync now**). |
| Kode HOTP ditolak | Klik **Next** sekali, atau sinkronkan ulang di layanan. |
| Pintasan tidak bekerja | Aplikasi lain mungkin memakainya. Ganti di **Settings**. |
| File backup tidak terbuka | Pastikan password benar dan file `.banuaauth` tidak rusak atau berubah. |
| Lupa master password | Vault lama tidak bisa dibuka. Tutup aplikasi, ganti nama file `%LOCALAPPDATA%\app.banua.authenticator\banua.sqlite3` (jangan dihapus), buka lagi, buat vault baru, lalu restore dari file backup. Tanpa backup, daftarkan ulang 2FA di tiap layanan. |
