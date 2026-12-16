# saola-kit

[English](README.md) | **Tiếng Việt**

Bộ công cụ cốt lõi của Saola dành cho **Laravel for Rust** (`laravel-rust`), cung cấp đầy đủ quy ước kiến trúc, CLI cấu hình & build đa nền tảng, xác thực Bearer kiểu Sanctum, giao thức SSR/CSR `SaolaPage` và i18n trên nền routing, database, auth và view của Laravel.

## Tài liệu hướng dẫn

- **English (Ưu tiên hiển thị mặc định)**
  - [Getting Started Without AI Agents](docs/getting-started.md)
  - [CLI & Multi-Platform Reference](docs/cli-and-multi-platform.md)
- **Tiếng Việt**
  - [Hướng dẫn từng bước (không cần AI agent)](docs/vi/getting-started.md) — Quy trình đầy đủ từ khởi tạo dự án mới đến đóng gói bộ cài phát hành (`.dmg`, `.msi`, `.exe`, `.deb`, `.AppImage`, `.rpm`, `.apk`, `.ipa`)
  - [Tham chiếu CLI & cấu hình đa nền tảng](docs/vi/cli-and-multi-platform.md) — Chi tiết toàn bộ lệnh `saola:*`, tham số, preset, biến môi trường và cấu trúc đầu ra `build/`
  - [Đặc tả ngôn ngữ Saola dùng chung](docs/ngon-ngu-saola-dung-chung.md)

## Khởi động nhanh (Ứng dụng đa nền tảng)

Xây dựng Web, Desktop (Tauri/Electron) và Mobile Native (SwiftUI iOS/macOS & Jetpack Compose Android) hoàn toàn bằng các lệnh CLI có sẵn, không cần tự viết tay `sao.config.json`:

```sh
# 1. Tạo dự án Laravel for Rust và thêm saola-kit
laravel new my-app --rust
cd my-app
cargo add saola-kit --features page,tokens
# thêm `providers.add(saola_kit::SaolaServiceProvider::new());` vào src/app.rs, rồi dựng màn hình đầu tiên
cargo run -- saola:install

# 2. Khởi tạo cấu hình đa nền tảng (default | unified | split-mobile | per-platform | multi-app)
cargo run -- saola:config:init --preset split-mobile \
  --name "My App" --id com.example.myapp \
  --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'

# 3. Cài đặt gói web/desktop và tự tạo các file cấu hình nền tảng còn thiếu (không ghi đè file đã sửa)
cargo run -- saola:add web native
cargo run -- saola:platform:init

# 4. Build tất cả target tương thích với máy đang chạy (hoặc chỉ định desktop / ios / android / web)
cargo run -- saola:build all --release

# 5. Tạo workflow GitHub Actions build bộ cài cho macOS, Windows, Linux và Android
cargo run -- saola:ci:init
```

## Bảng lệnh CLI

| Lệnh | Mục đích |
| --- | --- |
| `saola:agents` | Cài bộ hướng dẫn agent vào `.agents/saola/` và cập nhật `AGENTS.md` |
| `saola:config:init` | Khởi tạo hoặc đặt lại `sao.config.json` từ preset có sẵn |
| `saola:context:add` | Thêm/cập nhật context UI (`standalone`, `theme`, `admin-theme`) kèm `--mkdir` |
| `saola:app:add` | Thêm app phát hành mới (vd `user`, `admin`) với bundle ID và danh sách target riêng |
| `saola:app:target` | Ghi đè context, engine (`tauri`/`electron`/`swiftui`/`compose`/`ssr`/`spa`) hoặc thư mục cho từng target |
| `saola:config:show` | In bảng cấu hình đã phân giải (hỗ trợ `--json`) |
| `saola:add` | Cài thư viện và project vỏ cho `web`, `electron`, `native`, `ios`, `android` |
| `saola:platform:init` | Tạo các file cấu hình `platforms/*` còn thiếu (`Info.plist`, Gradle, `AndroidManifest.xml`…) mà không ghi đè chỉnh sửa của bạn |
| `saola:export-dist` | Xuất bảng route và link sang `storage/saola/dist-runtime.json` |
| `saola:build` | Xuất runtime, biên dịch view và đóng gói bộ cài (`all`, `desktop`, `ios`, `android`, `web`) |
| `saola:ci:init` | Tạo `.github/workflows/saola-release.yml` build đa hệ điều hành |

## Cài hướng dẫn cho coding agent

Sau khi thêm `saola-kit` và đăng ký `SaolaServiceProvider`, chạy tại thư mục gốc chứa `Cargo.toml`:

```sh
cargo run -- saola:agents
```

Lệnh sẽ chép các tài liệu kiến trúc và trình bày đi kèm phiên bản `saola-kit` vào `.agents/saola/` và thêm chỉ dẫn đọc vào `AGENTS.md`. Chạy lại sẽ giữ nguyên các file không thay đổi.

## Các feature của Cargo

| Feature | Mặc định | Mô tả |
| --- | --- | --- |
| `context` | Có | Chuẩn hóa host đa context (`ContextHosts`), `RouteIndex::href()` và `client_links()` |
| `envelope` | Có | Giao thức JSON `Envelope`, `PageResponse`, `ClientAuthProjection`, `ClientShare` |
| `i18n` | Có | `LanguageTree`/`LanguageJson`, `TextResolver` và `ClientCatalogs` (`X-Saola-Language`) |
| `masks` | Có | Trait `Mask<T>` và helper che dữ liệu nhạy cảm `PiiMask` |
| `module` | Có | `SaolaModule` & `ModuleRegistry` |
| `tokens` | Không | Lưu trữ token kiểu Laravel Sanctum (`personal_access_tokens`) và `SanctumGuard<U>` |
| `repository` | Không | Helper phân trang `PageParams`, `PageResult`, `CursorParams` |
| `smtp` | Không | Gửi mail qua SMTP (STARTTLS / TLS) dùng API `mail::to(...).send(...)` của Laravel |
| `view` | Không | SSR template MiniJinja cho view `.sao` đã biên dịch (`SSR_HELPERS` + `PageResponse::ssr`) |
| `page` | Không | Một handler trả lời cả HTML SSR/Shell (first load) lẫn JSON Envelope (SPA) qua `SaolaPage` |
| `permission` | Không | Phân quyền theo nhóm route (`ctx.module_with`, `ctx.require`, `ctx.enforce_with::<User>()`) |
| `full` | Không | Bật toàn bộ các feature trên |
| `cli` | Có | Các lệnh `saola:*` (install, add, config, platform:init, build, agents): sinh mã, chạy swiftc/gradle/npx. Server chỉ phục vụ thì tắt bằng `default-features = false` |

Ngoài ra có các feature driver CSDL (`database-postgres`, `database-mysql`, `database-sqlite`) để dùng cho bản build độc lập khi cần.

## Thiết lập cơ bản

```rust
use laravel::Application;
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, RouteEntry};

let provider = SaolaServiceProvider::new()
    .with_context(ContextSpec::new("web").with_hosts(["example.com"]))
    .with_route(RouteEntry::new("web.home", "/"));

Application::configure()
    .with_providers(move |providers| {
        providers.add(provider);
    });
```

Xem hướng dẫn chi tiết từng bước tại [docs/vi/getting-started.md](docs/vi/getting-started.md) và bảng lệnh đầy đủ tại [docs/vi/cli-and-multi-platform.md](docs/vi/cli-and-multi-platform.md).
