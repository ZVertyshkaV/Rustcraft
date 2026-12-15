# RustCraft

[![build](https://github.com/ZVertyshkaV/rustcraft/actions/workflows/build.yml/badge.svg)](https://github.com/ZVertyshkaV/rustcraft/actions/workflows/build.yml)
![platform](https://img.shields.io/badge/platform-Android%20arm64%20%7C%20Linux-3ddc84)
![rust](https://img.shields.io/badge/Rust-std%20only-dea584)

Воксельная игра в духе Minecraft на чистом Rust: без внешних крейтов, без Gradle
и без Java-кода в игре — только `std`, FFI и GLES2.

![Скриншот](screen.png)

## Скачать

- **Готовый APK** — [Releases](https://github.com/ZVertyshkaV/rustcraft/releases/latest)
- **Свежая сборка из main** — вкладка [Actions](https://github.com/ZVertyshkaV/rustcraft/actions):
  артефакты `RustCraft-apk` (телефон) и `RustCraft-windows` (ПК) в последнем
  успешном запуске.

APK подписан самодельным ключом из `android/signing-key.pem`. Если ставите сборку
поверх другой подписи — сначала удалите старую версию.

Требования: Android 7.0+ (API 24), arm64.

## Версия для ПК

`crates/pc` — отдельное окно Win32 с программным рендером: никаких OpenGL,
драйверов и внешних крейтов, только `std` и FFI к `user32`/`gdi32`. Собирается
в один `rustcraft.exe`, мир хранится в `%LOCALAPPDATA%\RustCraft\world.rcw`.

Управление: `WASD` — ходьба, `Space` — прыжок, `Shift` — бег, `F` — полёт,
`C` — творческий режим, `1`–`9`/`Q`/`E`/`R` — слоты, ЛКМ — копать (удержание —
автоповтор), ПКМ — ставить (удержание — автоповтор), `Esc` — пауза, `F3` —
отладка, `F6` — консоль формул, `G` — сменить мир лес/город. Полный список —
кнопка «УПРАВЛЕНИЕ» в главном меню и в паузе.

## Что уже есть

- Главное меню: `ИГРАТЬ`, `НОВЫЙ МИР: ЛЕС`, `НОВЫЙ МИР: ГОРОД`, `НАСТРОЙКИ`,
  `УПРАВЛЕНИЕ`, `ВЫХОД`, поле «Сид мира» (пустое — случайный, число или
  слово — детерминированный мир).
- Процедурная генерация: холмы, пещеры, деревья, вода, руды.
- Город: кварталы, дома, улицы, фонари, мосты через воду (изогнутый дощатый
  настил с перилами и опорами).
- Настройки: дальность, угол обзора, день/ночь, множитель скорости бега и
  банихопа (0.25×, 0.5..3.0).
- День и ночь, туман, освещение по граням, прозрачная вода.
- Творческий режим, полёт, хотбар на 12 слотов.
- Сенсорное управление: виртуальный стик, обзор свайпом, кнопки ломать/ставить.
- Сохранение мира в `world.rcw` (свой бинарный формат).
- Атлас текстур 256×256 генерируется в рантайме — в APK нет картинок.
  Отдельные текстуры у NPC, бомб, машин, грузовика и танка.

## Управление

| Где | Что делает |
| --- | --- |
| Левый нижний угол | виртуальный стик — ходьба |
| Правая половина | свайп — обзор |
| Тап по блоку | ломать / ставить |
| Кнопки HUD | прыжок, полёт, режим, слоты |

## Как это устроено

```
crates/core      движок: мир, блоки, игрок, рейкаст, мешер, HUD, шейдерный текст
crates/android   NativeActivity через FFI: EGL/GLES2, поток рендера, очередь ввода
crates/pc        ПК-версия: окно Win32 + программный рендер, без внешних крейтов
crates/desktop   утилита rustcraft-tools: сборка ассетов и отладка на ПК
android/         упаковщик APK на Python (zip + подпись по схеме v2, без SDK)
```

Особенности, из-за которых проект непохож на обычный Android-проект:

- **Нет Gradle и Android Studio.** `android/pack.py` сам собирает zip, правит
  `versionName`/`versionCode` в бинарном манифесте и подписывает APK схемой v2
  (RSA-2048 через `openssl`), а потом проверяет свою же подпись.
- **Java-часть фиксирована.** `MainActivity` — тонкая обёртка над
  `android.app.NativeActivity`: грузит библиотеку и прячет системный UI. Её
  `classes.dex` лежит в `android/base/` и не пересобирается.
- **Весь рендер в отдельном потоке.** EGL-контекст живёт в потоке рендера,
  Java-колбэки только ставят флаги, поэтому сворачивание и разворачивание не
  роняют приложение.

## Сборка

### GitHub Actions

Каждый push в `main` собирает APK (артефакт `RustCraft-apk`), а тег `v*`
дополнительно создаёт релиз с вложенным APK:

```sh
git tag v2.0 && git push origin v2.0
```

### Локально (Linux, macOS)

Нужны Rust и Android NDK (r26):

```sh
rustup target add aarch64-linux-android
export NDK=$HOME/android-ndk-r26d
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android24-clang
cargo build --release -p rustcraft-android --target aarch64-linux-android
RUSTCRAFT_DIST=none python3 android/pack.py
```

APK появится в `build/RustCraft.apk`.

### На самом телефоне (Alpine/proot, без NDK)

Собирается тем же `cargo` с `ld.lld` и заглушками системных библиотек —
конфиг лежит в `.cargo/config.toml` (в репозиторий не входит, он под конкретное
устройство):

```sh
cargo build --release -p rustcraft-android --target aarch64-linux-android
python3 android/pack.py          # положит APK в Downloads/QwenDownloads
```

### Десктоп

```sh
cargo run -p rustcraft-pc --release      # ПК-версия, окно Win32
cargo run -p rustcraft-desktop --bin rustcraft-tools -- shot   # утилиты
```

## Версия

Текущая сборка — **2.0**. Номер версии задаётся в двух местах:
`android/pack.py` (`VERSION_NAME`, `VERSION_CODE`) и `VERSION` в
`crates/android/src/lib.rs` (показывается в меню).
