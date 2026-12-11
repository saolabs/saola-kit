# Hướng dẫn làm dự án hoàn chỉnh với Saola Kit (Không cần AI Agent)

[English](../getting-started.md) | **Tiếng Việt**

Tài liệu này hướng dẫn từng bước từ lúc khởi tạo một dự án Laravel for Rust trắng cho đến khi chạy dev, kiểm thử và đóng gói bộ cài phát hành cho Web, Desktop (Tauri/Electron) và Mobile Native (SwiftUI & Jetpack Compose) hoàn toàn bằng các lệnh CLI chuẩn của `saola-kit`.

---

## Chuẩn bị môi trường (cài 1 lần)

- **Công cụ nền tảng**: Rust toolchain (`rustup`), Node.js 20+, `laravel-cli` (`cargo install laravel-cli`) và `saola-compiler` (`cargo install saola-compiler` để có `rust-saoc`).
- **Desktop (Tauri)**: bộ công cụ WebView của hệ điều hành (Xcode Command Line Tools trên macOS; WebKitGTK + `build-essential` trên Linux; WebView2 + MSVC Build Tools trên Windows).
- **Apple Native (iOS & macOS SwiftUI)**: máy macOS đã cài Xcode.
- **Android Native (Jetpack Compose)**: JDK 21 và Android SDK (`ANDROID_HOME`, hoặc cài tại `~/Library/Android/sdk` / `~/Android/Sdk`).
- **Thư viện `saola-native` cục bộ** *(khi chưa phát hành lên registry)*: đặt thư mục `saola-native` cạnh thư mục dự án (`../saola-native`) hoặc export `SAOLA_NATIVE_DIR=/đường/dẫn/tới/saola-native`.

---

## Bước 1: Tạo dự án & gắn `SaolaServiceProvider`

```sh
laravel new my-app --rust
cd my-app
cargo add saola-kit --features page,tokens,database-sqlite
```

Đăng ký các context (`web`, `app`, `mobile`, `api`) và các module trong `src/app.rs`:

```rust
use laravel::{Application, foundation::ApplicationBuilder};
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, ContextTarget};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(
                SaolaServiceProvider::new()
                    .with_context(ContextSpec::new("web").with_target(ContextTarget::WebHydrate))
                    .with_context(
                        ContextSpec::new("app")
                            .with_prefix("/app")
                            .with_target(ContextTarget::WebHydrate),
                    )
                    .with_context(
                        ContextSpec::new("mobile")
                            .with_prefix("/mobile")
                            .with_target(ContextTarget::WebHydrate),
                    )
                    .with_context(
                        ContextSpec::new("api")
                            .with_prefix("/api")
                            .with_target(ContextTarget::Api),
                    )
                    .with_module(Auth)
                    .with_module(Todos)
                    .with_minijinja_helpers(),
            );
        })
}
```

> Khai báo đầy đủ mọi context giao diện (`web`, `app`, `mobile`, `admin`…) trong `SaolaServiceProvider` để `saola:export-dist` và `saola:build` xuất tự động toàn bộ bảng route và link.

---

## Bước 2: Khởi tạo cấu hình đa nền tảng (`sao.config.json`) bằng lệnh

Không cần tự viết tay file JSON — chọn preset phù hợp rồi tinh chỉnh nếu muốn:

```sh
# Các preset hỗ trợ: default | unified | split-mobile | per-platform | multi-app
cargo run -- saola:config:init \
  --preset split-mobile \
  --name "My App" \
  --id com.example.myapp \
  --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'
```

Chỉnh engine riêng cho từng nền tảng (mặc định cả `desktop` và `mobile` đều là `tauri`):

```sh
# Đổi iOS sang SwiftUI và Android sang Jetpack Compose dùng context `mobile`
cargo run -- saola:app:target main ios --context mobile --engine swiftui
cargo run -- saola:app:target main android --context mobile --engine compose

# (Tuỳ chọn) Thêm context mới hoặc tách app admin riêng:
cargo run -- saola:context:add admin --mode standalone --mkdir
cargo run -- saola:app:add admin --title "My Admin" --id com.example.admin --context admin --guard admin

# Luôn kiểm tra lại bảng ánh xạ đã phân giải:
cargo run -- saola:config:show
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
      css/app.css         # Tự động được sao-dist và rust-saoc nạp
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
      lang/
  ```
- **Theme cài đặt trong admin (`admin-theme`)** — khi quản trị viên cài hoặc chuyển theme lúc runtime qua `theme.manifest.json`.

Không bao giờ đặt file `.css` trơ trọi ngay dưới `resources/saola/{context}/` hay `themes/{theme}/`; luôn đặt trong `assets/css/` để công cụ build tự nhận diện mà không phải khai báo thủ công trong `sao.config.json`.

---

## Bước 4: Cài gói phụ thuộc & tự tạo project các nền tảng

```sh
# 1. Cài công cụ Web và Desktop Tauri (truyền `electron` thay cho `native` nếu dùng Electron)
cargo run -- saola:add web native

# 2. Tự tạo các file cấu hình nền tảng còn thiếu (`Info.plist`, `Info.macos.plist`,
#    `SaolaNativeApp.swift`, Gradle, `AndroidManifest.xml`, `SaolaNativeActivity.kt`,
#    `local.properties`, thư mục context...)
cargo run -- saola:platform:init
```

### Ranh giới quyền chỉnh sửa (File của bạn vs Code sinh tự động)

- **File do bạn quản lý (lệnh `saola:platform:init` và `saola:build` KHÔNG BAO GIỜ ghi đè khi đã tồn tại trừ khi có `--force`)**:
  - `platforms/ios/Info.plist`, `platforms/ios/Info.macos.plist`, `platforms/ios/SaolaNativeApp.swift`
  - `platforms/android/settings.gradle.kts`, `build.gradle.kts`, `app/build.gradle.kts`, `AndroidManifest.xml`, `SaolaNativeActivity.kt`, `local.properties`
  - `platforms/tauri/src-tauri/` (`tauri.conf.json`, `icons/`, `Cargo.toml`, `src/`)
  - `platforms/electron/main.mjs`
- **Thư mục do compiler sinh ra (được ghi đè mỗi lần build — không sửa tay)**:
  - `platforms/ios/generated/*.swift`
  - `platforms/android/generated/*.kt`
  - `platforms/web/generated/**`

---

## Bước 5: Xây dựng module backend & màn hình `.sao`

1. **Đặt tên route theo context**:
   - Route `web.*`: dùng session cookie + CSRF.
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
   - Luôn dùng `App.Router.href('<tên route>')` hoặc `href('<tên route>')`. `sao-dist` sẽ từ chối build nếu còn đường dẫn viết cứng chưa gắn marker `sao-allow-url`.
4. **Dùng cú pháp dùng chung nếu muốn chia sẻ view giữa Web và Native**:
   - Sử dụng `@useAuth`, `@state(...)`, `@bind(...)`, `@if`, `#foreach`, `App.API.getHttpService()`, `App.Auth`, `App.Router`.

---

## Bước 6: Phát triển & kiểm thử cục bộ

```sh
# 1. Chạy server backend + Web SSR
cargo run -- serve

# 2. Chạy Desktop Tauri chế độ dev (hot reload)
cargo run -- saola:build desktop --codegen-only
(cd platforms/tauri && npx tauri dev)

# 3. Build nhanh bản Native cho Simulator / Emulator (bỏ bước nén .dmg để nhanh hơn)
cargo run -- saola:build ios --no-installer
cargo run -- saola:build ios --platform macos --no-installer
cargo run -- saola:build android
```

---

## Bước 7: Đóng gói phát hành (Release) & CI đa hệ điều hành

### Build trực tiếp trên máy cá nhân

Truyền `SAOLA_DIST_API_URL` trỏ tới domain API production khi build các bản cài đặt độc lập:

```sh
# Build mọi target đang bật tương thích với OS hiện tại
SAOLA_DIST_API_URL=https://api.example.com cargo run -- saola:build all --release

# Hoặc build riêng từng nền tảng:
cargo run -- saola:build desktop --release                 # -> build/desktop/ (.dmg/.app, .msi/.exe, .deb/.AppImage/.rpm)
cargo run -- saola:build ios --platform macos --release    # -> build/macos/<App>.app + <App>.dmg
cargo run -- saola:build android --release                 # -> build/android/<App>.apk
cargo run -- saola:build ios --device --release            # -> build/ios/<App>.ipa (cần biến môi trường ký số Apple)
```

### Tự động hóa build cho cả macOS, Windows và Linux bằng CI

```sh
cargo run -- saola:ci:init
git add .github/workflows/saola-release.yml && git commit -m "chore: add release workflow"
git tag v1.0.0 && git push --tags
```

Lệnh `saola:ci:init` tạo sẵn `.github/workflows/saola-release.yml` chạy matrix trên `macos-latest`, `windows-latest` và `ubuntu-latest` để build trọn bộ cài Desktop (Tauri), Android (`.apk`) và macOS SwiftUI (`.dmg`).

### Checklist thủ công trước khi đưa lên Store

1. **Thay bộ icon app**: trong `platforms/tauri/src-tauri/icons/`, `platforms/android/app/src/main/res/`, và `Assets.xcassets` / `Info.plist` cho Apple.
2. **Ký số phát hành (Code Signing)**:
   - **iOS / macOS**: cung cấp `SAOLA_SIGN_IDENTITY` và `SAOLA_IOS_PROVISION_PROFILE` khi chạy `saola:build ... --device --release`; chạy `xcrun notarytool` cho `.dmg` nếu phát hành ngoài Mac App Store.
   - **Android**: cấu hình keystore release (`signingConfigs`) trong `platforms/android/app/build.gradle.kts` (chạy thêm `:app:bundleRelease` nếu nộp `.aab` lên Google Play).
   - **Windows**: thêm thông tin chứng chỉ ký số trong `platforms/tauri/src-tauri/tauri.conf.json`.
