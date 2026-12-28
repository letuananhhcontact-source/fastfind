<p align="center"><img src="assets/logo.svg" width="96" alt="Logo FastFind"></p>

<h1 align="center">FastFind</h1>

<p align="center">Gõ vài chữ là ra file, trên mọi ổ đĩa và cả ổ mạng.<br>Nhìn thấy nội dung bên trong, kể cả file Photoshop, Illustrator và EPS, trước khi mở.</p>

<p align="center"><a href="README.md">English</a></p>

<p align="center"><img src="assets/demo.gif" width="860" alt="Gõ hai từ trong FastFind, poster Photoshop hiện ở khung xem trước rồi được phóng to"></p>

FastFind là app tìm file cho Windows 11, viết bằng Rust, có giao diện tiếng Việt và tiếng Anh (đổi trong menu **⋯**).

## Bạn có gặp cảnh này không?

Khách gọi, cần gấp file thiết kế tháng trước. Bạn nhớ mang máng là "phương án quầy", nhưng không nhớ nó nằm ở ổ C, ổ D hay ổ mạng của công ty.

Bạn mở File Explorer, gõ tên vào ô tìm rồi ngồi nhìn thanh màu xanh chạy. Hết ổ này lại sang ổ khác. Cuối cùng hiện ra năm file gần giống tên nhau, bốn file chỉ có biểu tượng trắng. Bạn mở Photoshop, chờ, không phải file cần tìm. Đóng lại, mở file tiếp theo.

Mỗi lần chỉ mất vài phút, nhưng ngày nào cũng lặp lại. FastFind được làm ra để bỏ hẳn đoạn chờ đó.

## Từ nỗi đau đến giải pháp

### 1. "Tìm lâu quá"

**Nỗi đau:** ở những nơi Windows chưa lập chỉ mục, File Explorer phải lục từng thư mục mỗi lần bạn tìm.

**Giải pháp:** FastFind ghi nhớ sẵn tên của mọi file và theo dõi thay đổi trên ổ đĩa. Kết quả hiện ra ngay khi bạn đang gõ.

> Trên máy thử có hơn 1,7 triệu file và thư mục, các câu tìm đo được mất khoảng 0,02 đến 0,3 giây.

### 2. "Không nhớ file nằm ở ổ nào"

**Nỗi đau:** phải vào từng ổ, từng thư mục mạng để tìm lại cùng một cái tên.

**Giải pháp:** một ô tìm cho tất cả: ổ trong máy, ổ cắm ngoài và ổ mạng. Muốn thu hẹp thì chọn ổ, hoặc gõ `D:` trước từ cần tìm.

### 3. "Rõ ràng có file mà tìm không ra"

**Nỗi đau:** lúc lưu gõ không dấu, lúc tìm gõ có dấu. Hoặc chỉ nhớ một từ trong tên file và một từ trong tên thư mục.

**Giải pháp:** FastFind hiểu tiếng Việt.

- Gõ `bao cao` ra cả `Báo cáo` lẫn `bao_cao`.
- Gõ `báo cáo` thì tên đúng dấu lên đầu, tên không dấu vẫn có, tên sai dấu như `Bảo cao su` bị loại.
- Gõ `ke toan quy` ra `Kế toán\2026\Báo cáo quý 3.xlsx`, dù "kế toán" chỉ có trong tên thư mục.

### 4. "Phải mở từng file mới biết đúng hay sai"

**Nỗi đau:** File Explorer chỉ xem trước được loại file mà máy có sẵn bộ hỗ trợ. Với file Photoshop, Illustrator, EPS thường chỉ thấy biểu tượng, nên phải mở phần mềm nặng chỉ để nhìn một cái.

**Giải pháp:** rê chuột hoặc chọn file là nội dung hiện ở khung bên phải. Bộ đọc PSD có sẵn trong app, **không cần cài Photoshop**; file Illustrator (`.ai`) lưu kèm PDF cũng xem được mà **không cần Illustrator**.

### 5. "Xem trước bé quá, không đọc được chữ"

**Nỗi đau:** ảnh xem trước nhỏ, không soi được chi tiết của một tấm poster lớn.

**Giải pháp:** khung xem trước là chỗ xem thật sự: phóng to, kéo đi mọi phía, có thanh trượt dọc và ngang, bản đồ nhỏ cho biết đang ở đâu, xoay và xem toàn màn hình. PDF, Illustrator và EPS phóng lớn vẫn nét.

### 6. "Kết quả lẫn lộn, không biết file nào mới nhất"

**Nỗi đau:** hàng trăm kết quả, trong đó có cả file rác của phần mềm.

**Giải pháp:** file khớp nhất lên đầu, file của hệ thống và phần mềm bị đẩy xuống. Lọc theo loại, dung lượng, ngày sửa, ngày tạo và ổ đĩa. Chưa gõ gì thì app hiện sẵn các file bạn vừa làm gần đây.

### 7. "Kéo file vào chat mà cứ khựng"

**Nỗi đau:** tìm được file rồi, kéo sang khung chat hay phần mềm khác thì ảnh đang kéo giật, có lúc biến mất.

**Giải pháp:** kéo thẳng từ kết quả sang app khác, một file hay hàng trăm file đều được. FastFind tự vẽ ảnh đi theo con trỏ nên vẫn mượt khi app bên kia đang bận.

## So với File Explorer

| Việc cần làm | File Explorer | FastFind |
|---|---|---|
| Tìm trên mọi ổ | Nhanh ở nơi đã lập chỉ mục, nơi khác phải quét lại | Mọi ổ đều được ghi nhớ sẵn |
| Tìm trên ổ mạng | Thường phải quét qua mạng mỗi lần tìm | Tìm ngay trong bộ nhớ, sau lần quét đầu |
| Tiếng Việt | Không ưu tiên theo dấu | Đúng dấu lên đầu, thiếu dấu vẫn ra |
| Xem trước file Photoshop, Illustrator, EPS | Cần cài thêm phần hỗ trợ | Có sẵn (EPS cần Ghostscript) |
| Phóng to, kéo khi xem trước | Tuỳ loại file | Có với ảnh, file thiết kế, PDF và Office |
| Gọi ra từ bất cứ đâu | Mở cửa sổ rồi bấm vào ô tìm | Một phím tắt |
| Tìm chữ **bên trong** file | **Có**, ở nơi đã lập chỉ mục | Chưa có |
| Đổi tên, xoá, di chuyển file | **Có** | Chưa có, bấm "Mở thư mục chứa" để làm trong Explorer |

FastFind không thay thế File Explorer. Nó lo phần **tìm và xem**, còn Explorer vẫn lo phần quản lý file.

## Các chức năng

**Xem trước được**

| Nhóm | Loại file |
|---|---|
| Thiết kế | Photoshop (.psd, .psb), Illustrator (.ai), EPS, PS; ảnh thu nhỏ có sẵn trong CDR, INDD, Sketch, Figma, Procreate, XD |
| Tài liệu | PDF, Word, Excel, PowerPoint, CSV, Markdown, file chữ và mã nguồn |
| Ảnh | JPG, PNG, WebP, GIF, SVG, AVIF, TIFF, HEIC và ảnh RAW của máy ảnh |
| Phim, nhạc | MP4, MOV, WebM, MKV, MP3, WAV, FLAC, M4A |
| Khác | Phông chữ; danh sách file bên trong ZIP, RAR, 7Z |

Một số loại như HEIC, phim hay file nén còn tuỳ vào bộ giải mã có trong Windows.

**Xem và sắp xếp:** bốn kiểu xem (chi tiết, biểu tượng nhỏ, vừa, lớn); sắp theo độ khớp, tên, đường dẫn, loại, dung lượng, ngày sửa, ngày tạo.

**Thông tin file:** dung lượng, ngày tạo, ngày sửa, kích thước ảnh và các thông tin riêng của từng loại.

**Thao tác:** mở, mở bằng phần mềm khác, mở thư mục chứa, sao chép file, sao chép đường dẫn, kéo thả sang app khác.

**Chạy ngầm:** đóng cửa sổ thì app thu về khay hệ thống. Có thể bật tự chạy cùng Windows.

**Riêng tư:** chỉ mục nằm cạnh file chạy trên máy bạn. App không có chức năng nào gửi tên file hay nội dung file ra ngoài.

### Cách gõ để tìm

| Gõ | Kết quả |
|---|---|
| `bao cao quy` | Có đủ ba từ, ở tên file hoặc tên thư mục chứa nó |
| `"báo cáo quý"` | Đúng nguyên cụm |
| `poster !cu` | Có "poster", bỏ những tên có "cu" |
| `*.pdf` | Mọi file PDF |
| `ext:psd;ai` | Chỉ các đuôi này |
| `size:>100mb` | Lớn hơn 100 MB |
| `D: hoa don` | Chỉ tìm trong ổ D |
| `folder: 2026` | Chỉ tìm thư mục |

### Phím tắt

| Phím | Việc |
|---|---|
| `Ctrl+Alt+F` | Gọi FastFind từ mọi nơi (nếu phím này đã có app khác dùng: `Ctrl+Shift+Space`) |
| `Ctrl+Enter` | Mở thư mục chứa file |
| `Ctrl+C` / `Ctrl+Shift+C` | Sao chép file / sao chép đường dẫn |
| `Ctrl+P` / `Ctrl+B` | Bật, tắt khung xem trước / thanh bên |
| `Phím cách` | Xem toàn màn hình |
| `Ctrl` + lăn chuột | Phóng to, thu nhỏ |
| `Shift` + lăn chuột, `Alt` + mũi tên | Dời nội dung |
| `Ctrl` + `+`, `-`, `0` | Phóng to, thu nhỏ, về vừa khung |
| `F5` | Quét lại các ổ |

## Cài đặt

**Tải về dùng ngay:** lấy `FastFind.exe` ở trang [Releases](https://github.com/letuananhhcontact-source/fastfind/releases/latest), đặt vào một thư mục riêng rồi mở. App lưu chỉ mục và cài đặt ngay bên cạnh file chạy. Lần đầu mở, app cần một lúc để quét các ổ.

File chưa có chữ ký số nên Windows có thể hiện cảnh báo SmartScreen ở lần mở đầu.

**Tự biên dịch:** cần Windows 11, [Rust](https://rustup.rs) và bộ công cụ biên dịch C++ của Visual Studio kèm Windows SDK. WebView2 đã có sẵn trong Windows 11.

```powershell
git clone https://github.com/letuananhhcontact-source/fastfind.git
cd fastfind
cargo build --release --bin FastFind
```

File chạy nằm ở `target\release\FastFind.exe`.

- **Xem EPS trọn vẹn:** cài Ghostscript hoặc PDF24 (có kèm Ghostscript). Không có thì app hiện ảnh nhỏ lưu trong file, nếu file có.
- **Thêm thư mục mạng chưa gắn thành ổ:** bấm **Thêm nơi tìm** ở thanh bên rồi dán đường dẫn, ví dụ `\\maychu\thumuc`.

## Những điều chưa làm được

- Chỉ tìm theo tên file và thư mục, chưa tìm chữ bên trong file.
- PSD lưu không kèm ảnh gộp thì app tự ghép từ các layer, chưa vẽ được hiệu ứng layer và layer chỉnh màu.
- File EPS rất nặng có thể mất 15 đến 30 giây ở lần xem đầu, các lần sau nhanh hơn nhiều.
- App giữ chỉ mục trong bộ nhớ: khoảng 350 đến 500 MB RAM trên máy thử có hơn 1,7 triệu mục.

## Dành cho người phát triển

```powershell
cargo test --lib                          # chạy kiểm thử
cargo build --profile fast --bin FastFind # biên dịch nhanh khi đang sửa
FastFind.exe --tag=dev --only=D:\Mau --lang=vi  # bản chạy thử riêng, chỉ đọc một thư mục
```

| Thư mục | Nội dung |
|---|---|
| `src/engine.rs`, `src/volume.rs` | Chỉ mục trong bộ nhớ, quét và theo dõi các ổ |
| `src/search.rs`, `src/fold.rs` | Phân tích câu tìm, xếp hạng, xử lý dấu tiếng Việt |
| `src/preview/` | Bộ đọc từng loại file |
| `src/gui.rs`, `src/server.rs` | Cửa sổ Windows và phần nối với giao diện |
| `src/app/` | Kéo thả, menu của Explorer, mở và sao chép file |
| `src/lang.rs`, `ui/lang.js` | Ngôn ngữ giao diện: mỗi câu viết sẵn cả hai thứ tiếng cạnh nhau |
| `ui/` | Giao diện hiển thị qua WebView2 |

## Tác giả

LE TUAN ANH ([@letuananhhcontact-source](https://github.com/letuananhhcontact-source)). Gặp lỗi hoặc muốn góp ý, bạn mở một mục ở [Issues](https://github.com/letuananhhcontact-source/fastfind/issues).

## Giấy phép

Phát hành theo [giấy phép MIT](LICENSE).
