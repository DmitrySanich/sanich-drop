# Sanich Drop

**Лаунчер и установщик собственных игр от Diman Trans.** Тёмный интерфейс в духе Steam, нативный Rust-бэкенд и установщик для Windows.

![Sanich Drop](docs/screenshot.png)

## Скачать

Готовый установщик лежит в разделе [Releases](https://github.com/DmitrySanich/sanich-drop/releases/latest):

**[SanichDrop-Setup-1.0.0.exe](https://github.com/DmitrySanich/sanich-drop/releases/latest/download/SanichDrop-Setup-1.0.0.exe)** · 2,6 MB

SHA-256:

```text
B85FB980CA1EB5A00CF6F155925CE62C372D3C615B9C06F9B849BEFEE0C50285
```

Установка не требует прав администратора: приложение ставится в профиль пользователя (`%LOCALAPPDATA%\Programs\SanichDrop`), ярлык создаётся на рабочем столе и в меню «Пуск».

**Требования:** Windows 10/11 x64. На Windows 11 компонент WebView2 уже есть; на Windows 10 может потребоваться [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

## Что умеет

- **Библиотека в стиле Steam** — обложки 600 × 900, широкая обложка при наведении, установка, обновление, удаление и запуск игр.
- **Установка из облака** — скачивание ZIP-архива по прямой ссылке (Google Диск, Яндекс Диск, Dropbox и т. п.), проверка SHA-256, распаковка в выбранную папку, автоматический поиск главного `.exe` и создание ярлыка.
- **Загрузки** — очередь, прогресс и управление текущими загрузками прямо в приложении.
- **Скриншоты** — снимок экрана по горячей клавише (по умолчанию **F12**) работает только во время игры, запущенной из лаунчера. Клавишу можно переназначить, если она занята другой программой (например, Steam). Папку для снимков можно выбрать в разделе «Скриншоты».
- **Раздел «Издатель»** — защищён паролем: добавление игр в библиотеку, название, ссылка на архив и обложки.
- **Настройки и состояние** — размер окна запоминается между запусками, каталог игр и параметры хранятся в `%APPDATA%\SanichDrop\settings.json`.
- **Нативный установщик** — Inno Setup, без консольного окна и без фоновых процессов.

## Как это устроено

| Папка | Назначение |
| --- | --- |
| `rustapp/` | Rust-бэкенд: HTTP-сервер на `127.0.0.1`, окно WebView2 (`tao` + `wry`), установка игр, хоткей и скриншоты |
| `ui/` | Интерфейс: HTML, CSS и JavaScript без сборщика |
| `installer/` | Сценарий Inno Setup |
| `assets/` | Иконка приложения |
| `docs/` | Скриншоты для README |

Бэкенд отдаёт статику из папки `ui` рядом с `.exe`, поэтому приложение работает офлайн и не требует Node.js. Обложки и каталог подтягиваются по ссылке из настроек либо добавляются через раздел «Издатель».

## Сборка из исходников

Нужны:

- Rust (MSVC toolchain) и Visual Studio Build Tools с Windows SDK;
- [Inno Setup 6](https://jrsoftware.org/isinfo.php) — по умолчанию в `%LOCALAPPDATA%\Programs\Inno Setup 6`;
- `windres` из MSYS2/MinGW для встраивания иконки и версии в `.exe`.

Сборка одной командой из корня проекта:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\build_release.ps1
```

Скрипт собирает release-версию, готовит папку `release\stage\SanichDrop`, кладёт рядом `WebView2Loader.dll` и собирает установщик:

```text
release\SanichDrop-Setup-1.0.0.exe
release\SHA256SUMS.txt
```

Тихая установка для проверки:

```powershell
.\release\SanichDrop-Setup-1.0.0.exe /VERYSILENT /NORESTART /SUPPRESSMSGBOXES
```

## Технологии

Rust 2021 · `tao` / `wry` (WebView2) · `ureq` · `zip` · `sha2` · `serde` · HTML/CSS/JS · Inno Setup 6

---

Автор: **Diman Trans** · Sanich Drop v1.0.0
