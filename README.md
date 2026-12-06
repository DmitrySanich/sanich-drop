# Sanich Drop

**Лаунчер и установщик собственных игр от Diman Trans.** Библиотека в духе Steam, установка и запуск игр, скриншоты из игры и автообновляемый каталог. Ядро написано на **Rust**, интерфейс — локальная HTML/CSS/JS-страница, которую окно показывает через **WebView2** (wry + tao). Страница отдаётся встроенным HTTP-сервером на `127.0.0.1` со случайным портом; наружу приложение не ходит.

![Sanich Drop](docs/screenshot.png)

## Возможности

- **Библиотека в стиле Steam** — обложки 600 × 900, широкая обложка при наведении, установка, обновление, удаление и запуск игр.
- **Три темы оформления** — «Стандартная» (тёмная Steam-палитра), «Тёмная» и «Белая». Переключатель — круглая иконка в правом верхнем углу: при наведении раскрывается меню, выбор сохраняется между запусками.
- **Установка из облака** — скачивание ZIP-архива по прямой ссылке (Google Диск, Яндекс Диск, Dropbox и т. п.), проверка SHA-256, распаковка в выбранную папку, автоматический поиск главного `.exe` и создание ярлыка.
- **Загрузки** — очередь, прогресс, скорость, ETA и отмена установки.
- **Скриншоты** — снимок экрана по горячей клавише (по умолчанию **F12**) работает только во время игры, запущенной из лаунчера. Клавишу можно переназначить, если она занята другой программой (например, Steam). Папку для снимков можно выбрать в разделе «Скриншоты».
- **Раздел «Издатель»** — защищён паролем: добавление игр в библиотеку, название, ссылка на архив и обложки.
- **Настройки и состояние** — размер окна запоминается между запусками, каталог игр и параметры хранятся в `%APPDATA%\SanichDrop\settings.json`.
- **Установщик** — Inno Setup, без консольного окна, без прав администратора и без фоновых служб.

## Скачать

Готовый установщик лежит в разделе [Releases](https://github.com/DmitrySanich/sanich-drop/releases/latest):

**[SanichDrop-Setup-1.1.4.exe](https://github.com/DmitrySanich/sanich-drop/releases/latest/download/SanichDrop-Setup-1.1.4.exe)** · 2,7 МБ

SHA-256:

```text
68CE3E35214DC66E5A98318CBFB6463AA8129E26DE59B9775F581DA9DBC96D71
```

Установка не требует прав администратора: приложение ставится в профиль пользователя (`%LOCALAPPDATA%\Programs\SanichDrop`), ярлык создаётся на рабочем столе и в меню «Пуск».

**Требования:** Windows 10/11 x64 и WebView2 Runtime. В Windows 11 и актуальной Windows 10 он уже установлен; на старых сборках Windows 10 может понадобиться [Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

## Как это устроено

| Папка | Назначение |
| --- | --- |
| `rustapp/` | Ядро на Rust: окно `tao`, WebView2 через `wry`, встроенный HTTP-сервер, установка игр, хоткей и скриншоты |
| `ui/` | Интерфейс: `index.html`, `style.css`, `app.js` |
| `installer/` | Сценарий Inno Setup |
| `assets/` | Иконка приложения |
| `docs/` | Скриншоты для README |

Каталог и обложки подтягиваются по ссылке из настроек либо добавляются через раздел «Издатель». Всё состояние хранится в `%APPDATA%\SanichDrop\settings.json`.

## Сборка из исходников

Нужны:

- Rust (GNU-цель `x86_64-pc-windows-gnu`) и `windres` из MSYS2/MinGW для встраивания иконки и версии в `.exe`;
- [Inno Setup 6](https://jrsoftware.org/isinfo.php) — по умолчанию в `%LOCALAPPDATA%\Programs\Inno Setup 6`.

Сборка одной командой из корня проекта:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\build_release.ps1
```

Скрипт собирает release-версию, готовит папку `release\stage\SanichDrop` (exe, `WebView2Loader.dll`, `ui\`) и собирает установщик:

```text
release\SanichDrop-Setup-1.1.4.exe
release\SHA256SUMS.txt
```

Тихая установка для проверки:

```powershell
.\release\SanichDrop-Setup-1.1.4.exe /VERYSILENT /NORESTART /SUPPRESSMSGBOXES
```

## Технологии

Rust 2021 · `wry` / `tao` / WebView2 · `ureq` · `zip` · `sha2` · `serde` · `image` · `windows-sys` · Inno Setup 6

---

Автор: **Diman Trans** · Sanich Drop v1.1.4
