# Tham chiếu CLI & Cấu hình Đa nền tảng

[English](../cli-and-multi-platform.md) | **Tiếng Việt**

Tổng hợp đầy đủ toàn bộ lệnh CLI, tham số, preset, quy tắc kế thừa, biến môi trường và cấu trúc thư mục đầu ra `build/` của `saola-kit`.

---

## Chi tiết các lệnh CLI

Các lệnh chạy được ở mọi thư mục trong ứng dụng.

- Mọi việc nằm trong một lệnh `saola`. Cài một lần cho mỗi máy bằng `cargo install saola-compiler`; lệnh dùng đúng `@saolabs/builder` dự án đã khoá. Đừng dùng `npx saola`: gói npm tên đó không phải của Saola.
- `saola new <tên>` tạo ứng dụng: `laravel new <tên> --rust`, saola-kit kèm provider trong `src/app.rs`, rồi `saola install`.
- Mỗi lệnh ở trang này là lệnh console của app: `saola build web` chính là `cargo run -- saola:build web`, dùng cách sau ở nơi chưa cài `saola`.
- Builder có thêm `saola check` (cú pháp và kiểu của `.sao`, `.ts`), `saola compile` (view, `--watch`, `--check`) và `saola dist` (một gói tĩnh).

### `saola config:init`

Khởi tạo hoặc đặt lại phần `apps` và `defaults` trong `sao.config.json` theo một preset kiến trúc.

```sh
saola config:init \
  --preset <default|native|unified|split-mobile|per-platform|multi-app> \
  [--name "Tên App"] [--id com.acme.app] [--api-url URL] [--force] [--config sao.config.json]
```

| Preset | Context được tạo | Ánh xạ mặc định |
| --- | --- | --- |
| `native` | `web`, `app` | web (SSR), macOS/iOS (SwiftUI), Android (Compose), Windows/Linux (native Rust) |
| `default` | `web` (`theme`), `app` (`standalone`) | `web -> web (ssr)`, `desktop -> app (tauri)`, `mobile -> app (tauri)` |
| `unified` | `web` (`theme`) | `web -> web (ssr)`, `desktop -> web (tauri)`, `mobile -> web (tauri)` |
| `split-mobile` | `web` (`theme`), `app` (`standalone`), `mobile` (`standalone`, extends `app`) | `desktop -> app (tauri)`, `mobile -> mobile (tauri)` |
| `per-platform` | `web`, `desktop`, `ios`, `android` | Mỗi nền tảng dùng một context riêng |
| `multi-app` | `web`, `app`, `admin`, `admin_mobile` | Tách hai app `user` và `admin` với bundle ID và guard riêng |

### `saola context:add`

Thêm hoặc cập nhật một context trong `sao.config.json`.

```sh
saola context:add <name> \
  [--extends CTX] [--views REL_PATH] \
  [--mode standalone|theme|admin-theme] [--theme NAME] \
  [--router history|hash] [--guard NAME] [--fallback-layout LAYOUT] \
  [--mkdir] [--force] [--config sao.config.json]
```

Thêm `--mkdir` để tạo sẵn cây thư mục `resources/saola/<context>/{app,assets/css,views/{components,layouts,modules}}` (hoặc `themes/<theme>/...` khi dùng `--theme` / `--mode theme`).

### `saola app:add`

Thêm một sản phẩm app phát hành (`user`, `admin`, `staff`…) vào mục `apps` của `sao.config.json`.

```sh
saola app:add <name> \
  [--title "Tên hiển thị"] [--id com.acme.admin] [--context CTX] [--api-url URL] \
  [--web CTX|false] [--desktop CTX|true|false] [--mobile CTX|true|false] \
  [--ios CTX] [--android CTX] \
  [--desktop-engine tauri|electron] [--mobile-engine tauri|swiftui|compose] \
  [--guard NAME] [--force] [--config sao.config.json]
```

### `saola app:target`

Ghi đè cấu hình của một target trên app mà không ảnh hưởng tới các target khác.

```sh
saola app:target <app> <target> \
  [--context CTX] [--engine ssr|spa|tauri|electron|swiftui|compose|native] \
  [--mode ssr|spa] [--id BUNDLE_ID] [--api-url URL] \
  [--out-dir DIR] [--platform-dir DIR] [--disable] [--config sao.config.json]
```

Các `<target>` hợp lệ: `web`, `desktop`, `macos`, `windows`, `linux`, `mobile`, `ios`, `android`.

### `saola config:show`

Hiển thị bảng cấu hình đã phân giải (hỗ trợ `--json`) kèm giá trị biến môi trường đã mở rộng.

```sh
saola config:show [app|app:target] [--json] [--release] [--config sao.config.json]
```

### `saola add`

Với preset `native`, `saola add native` tạo các dự án native đã cấu hình. Preset `default` vẫn dùng Tauri.

`web` (mọi target khác đều kèm nó) còn thêm `serverViews` vào `sao.config.json`, script npm `build:sao` và `dev:sao`, tiến trình `sao` trong script `dev` của skeleton, và `/storage/saola` vào `.gitignore`. Script và mục `serverViews` bạn tự đặt được giữ nguyên.

Cài đặt thư viện, gói npm và mã vỏ nền tảng cho `web`, `electron`, `native`, `ios`, `android`.

```sh
saola add [targets...] [--engine swiftui|compose|tauri] [--dry-run] [--config sao.config.json]
```

### `saola platform:init`

Tạo project nền tảng còn thiếu: project Xcode, project Gradle (kèm wrapper), project npm cho Electron, file mẫu cấu hình ký và thư mục view của context. Không ghi đè file đã tồn tại trừ khi truyền `--force`. Tự khởi tạo `sao.config.json` theo preset `default` nếu chưa có.

```sh
saola platform:init [spec] [--force] [--dry-run] [--config sao.config.json]
```

### `saola export-dist`

Xuất bảng route và liên kết chéo context từ `SaolaServiceProvider` ra file JSON.

```sh
saola export-dist [contexts...] [--out storage/saola/dist-runtime.json]
```

### `saola build`

Tự tạo file cấu hình thiếu, xuất runtime routes, biên dịch view và build bộ cài / gói phân phối.

```sh
saola build [spec] \
  [--platform ios|macos] [--device] [--no-installer] \
  [--codegen-only] [--skip-export] [--release] [--config sao.config.json]
```

- `spec`: `all` (mặc định), `<app>:all`, `web`, `desktop`, `ios`, `android`, `macos`, `windows`, `linux`, hoặc `<app>:<target>`.
- `--platform ios|macos`: chọn build SwiftUI cho iOS Simulator (`ios`) hay macOS Desktop (`macos`).
- `--device`: build bằng `xcodebuild` cho máy thật; thêm `--release` để archive. Có team id thì xuất `.ipa` đã ký, không thì archive chưa ký kèm cảnh báo.
- `--no-installer`: bỏ qua bước nén `.dmg` / `.ipa` khi cần build nhanh để test cục bộ.
- `--codegen-only`: chỉ xuất runtime và sinh mã `.swift`/`.kt`/dist, không đóng gói binary.
- `--skip-export`: dùng lại file `storage/saola/dist-runtime.json` đang có.
- Khi chạy `all`, các target không hỗ trợ trên hệ điều hành hiện tại (ví dụ `swiftui` trên Windows/Linux) được bỏ qua có thông báo và hiện trong bảng tổng kết.

### `saola ci:init`

Sinh file workflow GitHub Actions chạy trên `macos-latest`, `windows-latest` và `ubuntu-latest` cho tất cả target `tauri`, `compose`, `swiftui` đang cấu hình. Không ghi đè file đã chỉnh tay trừ khi dùng `--force`.

```sh
saola ci:init [--out .github/workflows/saola-release.yml] [--force] [--dry-run] [--config sao.config.json]
```

### `saola agents`

Cài tài liệu hướng dẫn agent đi kèm `saola-kit` vào `.agents/saola/`, bảy skill vào `.claude/skills/`, và thêm liên kết trong `AGENTS.md`.

```sh
saola agents
```

Lệnh không có tuỳ chọn. Gặp tài liệu hay skill bạn đã sửa thì lệnh dừng: dời tệp đó đi rồi chạy lại.

---

## Quy tắc kế thừa mặc định

- **Context**:
  - `macos` / `windows` / `linux` -> `desktop` -> `app.context` -> (`app` nếu có, không thì `web`)
  - `ios` / `android` -> `mobile` -> `app.context` -> (`app` nếu có, không thì `web`)
  - `web` -> `web`
- **Engine**: `desktop` và `mobile` mặc định dùng `tauri`; `web` mặc định dùng `ssr` (hoặc `spa` nếu `mode: "spa"`).
- **Xác thực**:
  - `web` (`ssr`): `mode: "cookie"` (cookie mã hóa + kiểm nguồn `SameOrigin`).
  - `desktop`, `mobile`, `ios`, `android`, `macos`, `windows`, `linux` và `web` (`spa`): `mode: "bearer"`.

---

## Cấu trúc đầu ra trong `build/`

### Dự án một app

| Target / Engine | Đường dẫn đầu ra |
| --- | --- |
| `web` (`ssr`) | `public/build/` (Vite) + `resources/views/<context>/` (template Jinja); không có entry `resources/js/<context>.ts` thì bundle nằm ở `public/saola/<context>/` |
| `web` (`spa`) | `build/web/` (gói SPA) + `platforms/web/generated/` (JS) |
| `desktop` (`tauri`) | `build/desktop/*.app`, `*.dmg`, `*.msi`, `*-setup.exe`, `*.deb`, `*.AppImage`, `*.rpm` (gói frontend tạm trong `build/tauri/<context>/`, JS của nó ở `platforms/tauri/generated/`) |
| `desktop` (`electron`) | `build/electron/<context>/` (chạy bằng `platforms/electron/main.mjs`, JS ở `platforms/electron/generated/`) |
| `ios` (`swiftui`, simulator) | `build/ios/<ExecName>.app` |
| `ios` (`swiftui --device`) | `build/ios/<ExecName>.app` và `build/ios/<ExecName>.ipa` |
| `macos` / `--platform macos` (`swiftui`) | `build/macos/<ExecName>.app` và `build/macos/<ExecName>.dmg` |
| `android` (`compose`) | `build/android/<ExecName>.apk` |

### Dự án nhiều app (`apps` có > 1 app, vd `user`, `admin`)

- Project từng nền tảng nằm trong `platforms/<app>/<engine|target>/`.
- Bộ cài đầu ra nằm trong `build/<app>/<bucket>/` (vd `build/admin/desktop/`, `build/user/android/`).
- File biên dịch trung gian Swift (`libSaolaNative.a`, `SaolaNative.swiftmodule`) được đặt ngoài `build/` tại `${SAOLA_SWIFT_CACHE:-$TMPDIR/saola-swift-build}` để thư mục `build/` chỉ chứa thành phẩm sạch sẽ.

---

## Biến môi trường

| Biến | Dùng bởi | Ý nghĩa |
| --- | --- | --- |
| `SAOLA_DIST_API_URL` | `sao.config.json`, `saola dist` | Ghi đè địa chỉ gốc của `api` khi đóng gói desktop/mobile |
| `SAOLA_COMPILER` | `saola build` | Đường dẫn chỉ định tới binary `rust-saoc` |
| `SAOLA_NATIVE_DIR` | `saola platform:init`, `saola build` | Đường dẫn thư mục `saola-native` (`swift/`, `kotlin/saolanative/` và crate desktop) |
| `SAOLA_SWIFT_CACHE` | `saola build` | Thư mục gốc cho DerivedData của Xcode |
| `SAOLA_APPLE_TEAM_ID` | `saola build` (SwiftUI) | Team id Apple, đặt trong `.env`; ghi đè `Signing.xcconfig` |
| `SAOLA_SIGN_IDENTITY` | `saola build` (SwiftUI) | Chứng chỉ ký số Apple (mặc định ad-hoc `-`) |
| `SAOLA_IOS_PROVISION_PROFILE` | `saola build --device` | **Tên** provisioning profile (không còn là đường dẫn tệp) |
| `SAOLA_IOS_ENTITLEMENTS` | `saola build` (SwiftUI) | Tệp entitlements |
| `SAOLA_ANDROID_KEYSTORE`, `SAOLA_ANDROID_STORE_PASSWORD`, `SAOLA_ANDROID_KEY_ALIAS`, `SAOLA_ANDROID_KEY_PASSWORD` | Gradle | Ký bản Android release, đặt trong `.env` (hoặc dùng `keystore.properties`) |
| `SAOLA_GRADLE_BIN` | `saola build` (Compose) | Đường dẫn chỉ định tới `gradle` / `gradlew` |
| `ANDROID_HOME` / `ANDROID_SDK_ROOT` | `saola platform:init`, Gradle | Thư mục Android SDK ghi vào `local.properties` |
| `JAVA_HOME` | `saola build` (Compose) | Đường dẫn JDK 21/17 (tự dò trên macOS/Linux nếu bỏ trống) |
