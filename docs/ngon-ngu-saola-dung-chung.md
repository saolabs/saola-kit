# Ngôn ngữ khai báo và xử lý logic bên trong file .sao

Ghi chú thảo luận ngày 07/12/2026. Đây là bản nháp để tiếp tục thiết kế. Cú pháp, runtime và các đích native vẫn đang được cân nhắc.

## Bài toán từ Lamson

Một ứng dụng đóng gói cần mang theo giao diện, tài nguyên và cấu hình khởi động. Khi chạy, ứng dụng lấy dữ liệu qua API, nhận sự kiện qua socket và có thể mở giao diện ngay cả khi mất mạng. Khả năng đọc dữ liệu hoặc gửi thao tác khi mất mạng phụ thuộc vào chính sách lưu cục bộ của sản phẩm.

Cần hỗ trợ hai trường hợp: dùng lại màn hình của context `app` đang phục vụ web, hoặc thiết kế màn hình riêng trong `desktop`, `mobile`, `android`, `ios`. **Context chọn tập màn hình. Đích biên dịch chọn cách hiển thị.** Chẳng hạn, cùng context `app` có thể được build cho web và Android; sau này bản Android có thể chuyển sang dùng context `mobile`.

## Điểm xuất phát và hướng đề xuất

`.sao` hiện là định dạng ghép nhiều phần trong một file. Directive khai báo dữ liệu; template là HTML với cú pháp Blade/Jinja; script thiên về TypeScript/JavaScript; style dùng CSS/SCSS. Ưu tiên thiết kế ngôn ngữ cho khai báo dữ liệu và logic xử lý. Người viết vẫn dùng HTML và CSS/SCSS. Khả năng dựng từng cấu trúc HTML và quy tắc CSS trên native là bài toán của tầng hiển thị.

Quy ước đề xuất: mỗi tên có một khai báo, một kiểu và một vai trò trong component. Dữ liệu nhận từ ngoài chỉ đọc; state thuộc component có thể cập nhật; giá trị dẫn xuất được tính từ dữ liệu khác; hàm hoặc action mô tả hành vi. Template tham chiếu các tên đó để hiển thị, tạo binding và nối sự kiện. Biến cục bộ trong vòng lặp có phạm vi riêng. Nếu giữ directive khai báo cũ, compiler đưa nó vào cùng bảng tên với script và báo lỗi tại nguồn khi có khai báo trùng. Vẫn cần chốt vai trò nào dùng directive, vai trò nào viết trong script.

Hiện compiler Rust đọc view `.sao` và sinh mã client JS hoặc template MiniJinja cho SSR. Đóng gói đầu ra web vào WebView đáp ứng yêu cầu mang giao diện theo bộ cài. Câu hỏi đang nghiên cứu là làm sao giữ nguồn `.sao` mà còn có thể dựng giao diện bằng widget native.

Đề xuất là phát triển phần ngôn ngữ dùng chung ngay trong `.sao`. Cú pháp có thể quen thuộc với người viết TypeScript, nhưng kiểu dữ liệu, cách cập nhật state và hành vi component phải có định nghĩa độc lập với JavaScript và DOM. Ví dụ, thao tác cắt khoảng trắng trên một chuỗi có thể có cùng hợp đồng trên mọi nền tảng. Truy vấn phần tử bằng CSS selector thì cần mô hình DOM, nên khi build native, compiler cần chỉ ra vị trí phụ thuộc đó.

| Thành phần | Trách nhiệm đề xuất |
|---|---|
| Ngôn ngữ logic | Định nghĩa kiểu, khai báo, biểu thức, hàm và tác vụ bất đồng bộ. Quy định cách đọc/ghi state, xử lý giá trị rỗng và lỗi để các đích chạy cùng hành vi. |
| Biểu diễn trung gian có kiểu (IR) | Ghi lại cây component, liên kết dữ liệu và hành vi sau khi kiểm tra kiểu. Ví dụ: ô nhập cập nhật `draft`; nút Gửi chỉ bật khi có nội dung; thao tác gửi có trạng thái chờ và kết quả. |
| Đích biên dịch và runtime | Mỗi đích thực hiện cùng hợp đồng bằng cơ chế tương ứng. Các phương án đã bàn gồm sinh component React Native, hoặc sinh trực tiếp SwiftUI và Jetpack Compose. Web tiếp tục có đường biên dịch HTML/JS. |

Phạm vi đề xuất ban đầu là UI và logic tương tác. API của sản phẩm cung cấp dữ liệu và giữ quyền quyết định nghiệp vụ. Chức năng thiết bị như chọn tệp hoặc chụp ảnh có hợp đồng có kiểu và phần thực thi theo nền tảng. View TypeScript hiện có tiếp tục theo đường build web; từng màn hình có thể chuyển dần sang tập tính năng dùng chung.

## Phép thử trước khi chốt đặc tả

Dùng cùng một file màn chat Lamson để build cho web và một đích native, ví dụ Android Compose. Kiểm tra bằng thao tác thật: nhập và gửi tin, giữ nội dung để thử lại khi gửi lỗi, nhận tin qua socket và cập nhật đúng dòng trong danh sách. Mở ứng dụng lúc mất mạng để kiểm tra giao diện khởi động từ bộ cài. Kết quả cần ghi rõ phần nào dùng chung nguyên vẹn, phần nào cần API nền tảng và phần nào compiler phải báo lỗi.

## Câu hỏi cho buổi thảo luận tiếp

1. Phần script dùng một tập con có kiểu của TypeScript hay cú pháp riêng? Hai lựa chọn diễn đạt giá trị rỗng, lỗi và bất đồng bộ như thế nào?
2. Khi state thay đổi, giá trị dẫn xuất và danh sách có khóa cập nhật theo thứ tự nào? Một tác vụ đang chờ xử lý ra sao khi người dùng rời màn hình?
3. Bộ component, layout, style và quy tắc trợ năng tối thiểu nào đủ cho màn chat trên cả web và native?
4. Nên chọn runtime dùng chung như React Native hay sinh mã trực tiếp cho từng nền tảng? So sánh bằng cùng một màn hình và ghi nhận chi phí tích hợp, gỡ lỗi, bảo trì.
