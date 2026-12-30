# Hướng dẫn làm dự án hoàn chỉnh với Saola Kit (Không cần AI Agent)

[English](../getting-started.md) | **Tiếng Việt**

Tài liệu này hướng dẫn từng bước từ lúc khởi tạo một dự án Laravel for Rust trắng cho đến khi chạy dev, kiểm thử và đóng gói bộ cài phát hành cho Web, Desktop (Tauri/Electron) và Mobile Native (SwiftUI & Jetpack Compose) hoàn toàn bằng các lệnh CLI chuẩn của `saola-kit`.

---

## Chuẩn bị môi trường (cài 1 lần)

- **Công cụ nền tảng**: Rust toolchain (`rustup`), Node.js 20+, Laravel CLI (`curl -fsSL https://laravel.com/install.sh | sh`) và `saola-compiler` (`cargo install saola-compiler` để có `saola` và `rust-saoc`).
- **Desktop (Tauri)**: bộ công cụ WebView của hệ điều hành (Xcode Command Line Tools trên macOS; WebKitGTK + `build-essential` trên Linux; WebView2 + MSVC Build Tools trên Windows).
- **Apple Native (iOS & macOS SwiftUI)**: máy macOS đã cài Xcode.
- **Android Native (Jetpack Compose)**: JDK 21 và Android SDK (`ANDROID_HOME`, hoặc cài tại `~/Library/Android/sdk` / `~/Android/Sdk`).
- **`saola-native` cho iOS/Android**: mã Swift và Kotlin không nằm trong crate, nên clone cạnh thư mục dự án (`git clone https://github.com/saolabs/saola-native.git ../saola-native`) hoặc export `SAOLA_NATIVE_DIR=/đường/dẫn/tới/saola-native`.

---

## Bước 1: Tạo dự án & dựng màn hình đầu tiên

Cài lệnh `saola` một lần cho mỗi máy (kèm luôn trình biên dịch), rồi tạo ứng dụng:

```sh
cargo install saola-compiler
saola new my-app
cd my-app
```

`saola new` chạy các bước dưới đây. Muốn tự làm, hoặc thêm vào ứng dụng đã có:

```sh
laravel new my-app --rust
cd my-app
cargo add saola-kit --features page,tokens
```

Thêm provider trần vào `src/app.rs`, ngay sau `Application::configure()`:

```rust
.with_providers(|providers| {
    providers.add(saola_kit::SaolaServiceProvider::new());
})
```

Rồi để `saola install` làm phần còn lại:

```sh
saola install
```

Lệnh này tạo `src/saola.rs` (các context `web`, `app`, `mobile`, `api` và route `/`), một màn hình `.sao` và `app.css` cho mỗi context, tệp vỏ `resources/views/_system/app.html`, rồi bỏ route chào mừng của skeleton trên `/`. Cho phần chạy trong trình duyệt, lệnh tạo entry Vite `resources/js/web.ts` và `vite.saola.ts` (các tên import như `@web/…`), rồi thêm cả hai vào `vite.config.ts` của skeleton; nếu bạn đã sửa tệp đó, lệnh in ra phần cần thêm. Nó không ghi đè tệp đã có. Layout gốc (`layouts/*`) và trang độc lập (`modules/*` không có `@extends`) tự động được bọc trong tệp vỏ khi biên dịch SSR.

Phiên đăng nhập của skeleton nằm trong database: bật Postgres, đặt `DATABASE_URL` trong `.env` (ví dụ `postgres://postgres:matkhau@127.0.0.1:5432/laravel?sslmode=disable`), rồi `cargo run -- migrate`.

---

## Bước 2: Khởi tạo cấu hình đa nền tảng (`sao.config.json`) bằng lệnh

Không cần tự viết tay file JSON — chọn preset phù hợp rồi tinh chỉnh nếu muốn:

```sh
# Các preset hỗ trợ: default | native | unified | split-mobile | per-platform | multi-app
saola config:init \
  --preset split-mobile \
  --name "My App" \
  --id com.example.myapp \
  --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'
```

Chỉnh engine riêng cho từng nền tảng (mặc định cả `desktop` và `mobile` đều là `tauri`):

```sh
# Đổi iOS sang SwiftUI và Android sang Jetpack Compose dùng context `mobile`
saola app:target main ios --context mobile --engine swiftui
saola app:target main android --context mobile --engine compose

# (Tuỳ chọn) Thêm context mới hoặc tách app admin riêng:
saola context:add admin --mode standalone --mkdir
saola app:add admin --title "My Admin" --id com.example.admin --context admin --guard admin

# Luôn kiểm tra lại bảng ánh xạ đã phân giải:
saola config:show
```

*(Lưu ý: `id` dạng `com.example.myapp` là cố định sau khi đã phát hành — nơi lưu Bearer token và mã định danh trên store phụ thuộc vào nó.)*

---

## Bước 3: Cấu trúc thư mục context chuẩn & 3 chế độ trình bày

Mọi context dưới `resources/saola/{context}/` tuân theo cùng một quy ước thư mục:

- **View trực tiếp (`standalone`)** — mặc định cho `mobile`, `app`, `desktop`, `admin`:
  ```text
  resources/saola/{context}/
    app/                  # Helper, store, service của client
    assets/
      css/app.css         # Tự động được saola dist và rust-saoc nạp
    views/
      components/
      layouts/
      modules/
        auth/index.sao
        todos/index.sao
  ```
- **Theme hệ thống (`theme`)** — dùng cho `web` khi có nhiều giao diện đổi lúc build/deploy:
  ```text
  resources/saola/web/
    app/
    assets/
    themes/{theme}/
      app/
      assets/css/app.css
      views/modules/...
  ```
- **Theme cài đặt trong admin (`admin-theme`)** — khi quản trị viên cài hoặc chuyển theme lúc runtime qua `theme.manifest.json`.

Không bao giờ đặt file `.css` trơ trọi ngay dưới `resources/saola/{context}/` hay `themes/{theme}/`; luôn đặt trong `assets/css/` để công cụ build tự nhận diện mà không phải khai báo thủ công trong `sao.config.json`.

---

## Bước 4: Cài gói phụ thuộc & tự tạo project các nền tảng

```sh
# 1. Cài công cụ Web và Desktop Tauri (truyền `electron` thay cho `native` nếu dùng Electron)
saola add web native

# 2. Tự tạo các file cấu hình nền tảng còn thiếu (`Info.plist`, `Info.macos.plist`,
#    `SaolaNativeApp.swift`, Gradle, `AndroidManifest.xml`, `SaolaNativeActivity.kt`,
#    `local.properties`, thư mục context...)
saola platform:init
```

### Ranh giới quyền chỉnh sửa (File của bạn vs Code sinh tự động)

- **File do bạn quản lý (lệnh `saola platform:init` và `saola build` KHÔNG BAO GIỜ ghi đè khi đã tồn tại trừ khi có `--force`)**:
  - `platforms/apple/` (Xcode project, `*.xcconfig`, `Info.plist`, `SaolaNativeApp.swift`)
  - `platforms/android/settings.gradle.kts`, `build.gradle.kts`, `app/build.gradle.kts`, `AndroidManifest.xml`, `SaolaNativeActivity.kt`, `local.properties`
  - `platforms/tauri/src-tauri/` (`tauri.conf.json`, `icons/`, `Cargo.toml`, `src/`)
  - `platforms/electron/` (`package.json`, `main.mjs`)
- **Thư mục do compiler sinh ra (được ghi đè mỗi lần build — không sửa tay)**:
  - `platforms/apple/generated/*.swift`
  - `platforms/android/generated/*.kt`
  - `platforms/web/generated/**`

---

## Bước 5: Xây dựng module backend & màn hình `.sao`

1. **Đặt tên route theo context**:
   - Route `web.*`: dùng session cookie; request ghi do `SameOrigin` kiểm (không có token CSRF).
   - Route `api.*`: dùng `Authorization: Bearer` qua `SanctumGuard<User>` (`tokens` feature). Không trộn xác thực cookie vào `/api/*` và không nhúng token vào HTML SSR.
   - Gắn `.page("<ctx>.modules.<module>.<view>")` cho route trang:
     ```rust
     ctx.get("/login", handlers::web_page)
         .name("auth.index")
         .page("web.modules.auth.index");
     ctx.get("/", handlers::page)
         .name("todos")
         .page("web.modules.todos.index");
     ```
2. **Tách rõ trách nhiệm từng màn hình**:
   - Đặt đăng nhập/đăng ký riêng ở `views/modules/auth/index.sao`, màn hình nghiệp vụ ở `views/modules/todos/index.sao`, chuyển màn hình qua `App.Router.go(...)`, `App.Router.replace(...)`, `App.Router.back()`.
3. **Không viết cứng URL nội bộ trong `.sao`**:
   - Luôn dùng `App.Router.href('<tên route>')` hoặc `href('<tên route>')`. `saola dist` sẽ từ chối build nếu còn đường dẫn viết cứng chưa gắn marker `sao-allow-url`.
4. **Dùng cú pháp dùng chung nếu muốn chia sẻ view giữa Web và Native**:
   - Sử dụng `@useAuth`, `@state(...)`, `@bind(...)`, `@if`, `#foreach`, `App.API.getHttpService()`, `App.Auth`, `App.Router`.

---

## Bước 6: Phát triển & kiểm thử cục bộ

```sh
# 1. Web: server, queue, Vite và trình biên dịch .sao
npm run dev

# 2. Chạy Desktop Tauri chế độ dev (hot reload)
saola build desktop --codegen-only
(cd platforms/tauri && npx tauri dev)

# 3. Build nhanh bản Native cho Simulator / Emulator (bỏ bước nén .dmg để nhanh hơn)
saola build ios --no-installer
saola build ios --platform macos --no-installer
saola build android
```

`npm run dev` biên dịch tệp `.sao` khi bạn lưu (`npm run build:sao` làm một lần): template vào `resources/views/<context>`, module client vào `resources/js/saola/<context>`. Commit cả hai. Sau đó Vite tự nạp lại trang. Cho production, `saola build web` biên dịch view rồi chạy `npm run build`, ghi ra `public/build`.

---

## Bước 7: Đóng gói phát hành (Release) & CI đa hệ điều hành

### Build trực tiếp trên máy cá nhân

Điền địa chỉ server vào `.env.production` (do `saola config:init` và `saola platform:init` tạo sẵn). Bản build có `--release` đọc tệp này cho mọi đích; build không có `--release` vẫn dùng địa chỉ local. Giá trị đặt trong shell hoặc CI được ưu tiên. Tệp này chỉ chứa cấu hình công khai: không để khóa bí mật ở đây, và commit tệp nếu CI build bản phát hành. Bản release còn trỏ `localhost` sẽ bị dừng.

```dotenv
# .env.production
SAOLA_DIST_API_URL=https://api.example.com
```

```sh
# Build mọi target đang bật tương thích với OS hiện tại
saola build all --release

# Hoặc build riêng từng nền tảng:
saola build desktop --release                 # -> build/desktop/ (.dmg/.app, .msi/.exe, .deb/.AppImage/.rpm)
saola build ios --platform macos --release    # -> build/macos/<App>.app + <App>.dmg
saola build android --release                 # -> build/android/<App>.apk
saola build ios --device --release            # -> build/ios/<App>.ipa (cần team id để có .ipa đã ký)
```

### Tự động hóa build cho cả macOS, Windows và Linux bằng CI

```sh
saola ci:init
git add .github/workflows/saola-release.yml && git commit -m "chore: add release workflow"
git tag v1.0.0 && git push --tags
```

Lệnh `saola ci:init` tạo sẵn `.github/workflows/saola-release.yml` chạy matrix trên `macos-latest`, `windows-latest` và `ubuntu-latest` để build trọn bộ cài Desktop (Tauri), Android (`.apk`) và macOS SwiftUI (`.dmg`).

### Checklist thủ công trước khi đưa lên Store

1. **Thay bộ icon app**: trong `platforms/tauri/src-tauri/icons/`, `platforms/android/app/src/main/res/`, và `Assets.xcassets` / `Info.plist` cho Apple.
2. **Ký số phát hành (Code Signing)**:
   - Khoá ký điền trong `.env`. `saola add native`, `saola platform:init` và `saola build` tự thêm các dòng còn thiếu, kèm cách lấy. Không điền vào `.env.production` (tệp đó được commit).
   - **iOS / macOS**: điền `SAOLA_APPLE_TEAM_ID`, hoặc chép `platforms/apple/Signing.example.xcconfig` thành `Signing.xcconfig` (đã gitignore); cũng có thể mở project bằng Xcode. Phát hành ngoài Mac App Store thì chạy `xcrun notarytool` cho `.dmg`.
   - **Android**: tạo tệp khoá bằng `keytool` rồi điền các dòng `SAOLA_ANDROID_*`, hoặc chép `platforms/android/keystore.properties.example` thành `keystore.properties` (đã gitignore). `--release` tạo cả `.apk` và `.aab` để nộp Google Play.
   - **Windows**: thêm thông tin chứng chỉ ký số trong `platforms/tauri/src-tauri/tauri.conf.json`.
