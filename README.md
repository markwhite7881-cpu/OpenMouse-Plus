# OpenMouse Studio

OpenMouse Studio — приложение для Windows x64 для настройки игровых мышей и клавиатур. В основе первого выпуска лежит [OpenMouse Desktop 1.4.0](https://github.com/OpenMouse-Project/Desktop/releases/tag/v1.4.0).

[Скачать установщик для Windows](https://github.com/markwhite7881-cpu/OpenMouse-Studio/releases/latest/download/OpenMouseStudioSetup.exe) · [История выпусков](https://github.com/markwhite7881-cpu/OpenMouse-Studio/releases)

## Начало работы

Запусти установщик и открой OpenMouse Studio. На экране обзора выбери подключённое устройство. В настройках можно переключить русский и английский языки и выбрать монохромную тему с белым акцентом.

- **Перенос чувствительности.** Выбери эталонную игру в профиле мыши и сохрани эталон. В режиме автоматического подбора Studio отслеживает новые игры и применяет подходящий DPI, когда удаётся надёжно измерить поворот камеры. Для Deadlock и CS2 доступны также сохранённые настройки Source 2.
- **MADLIONS MAD60 HE.** При подключении по USB доступны четыре слоя раскладки, Rapid Trigger, макросы, подсветка, локальные профили, калибровка и обмен файлами FGG HUB. Поддерживаемая ревизия — MAD60 Limit `373B:105D`, прошивка 1.06. [Подробности и проверка на устройстве](docs/mad60-he.md).
- **Обновления.** Установленная версия проверяет выпуски этого репозитория. Установка запускается по кнопке пользователя после проверки SHA-256. Вкладка обновлений позволяет проверить наличие нового выпуска вручную.

## Сборка для Windows

Требуются Rust с набором инструментов MSVC, Build Tools for Visual Studio с компонентами C++ и Node.js с npm. Выполни из корня репозитория следующие команды.

```powershell
npm ci
cargo test --locked --manifest-path gpui/Cargo.toml
cargo build --locked --release --manifest-path gpui/Cargo.toml
cargo build --locked --release --manifest-path gpui/installer/Cargo.toml
```

Приложение будет в `gpui/target/release/openmouse-gpui.exe`, установщик — в `gpui/installer/target/release/openmouse-installer.exe`. Для следующего релиза подними версию приложения и установщика, добавь заметки с этой версией в `gpui/js/lib/changelog.ts` и создай тег, например `v1.4.2`. GitHub Actions публикует установщик и `latest.json` с версией, адресом загрузки и контрольной суммой.

## Авторы и лицензия

OpenMouse Studio основан на разработках [OpenMouse Project](https://github.com/OpenMouse-Project/Desktop), [протоколе мышей](https://github.com/OpenMouse-Project/mouse-protocol) и [протоколе клавиатур](https://github.com/OpenMouse-Project/keyboard-protocol). Код распространяется на условиях [GNU AGPL-3.0-or-later](LICENSE).
