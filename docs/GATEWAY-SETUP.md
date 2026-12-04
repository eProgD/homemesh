# Gateway на Raspberry Pi 3, разработка на Mac

Программы Gateway ещё нет. Эта инструкция готовит Raspberry Pi, Mac и роутер к её разработке: код пишется и собирается на Mac, готовый файл копируется на Raspberry Pi и запускается там.

Команды сборки для Raspberry Pi ещё никто не проверял. Если что-то не сработает, исправьте этот файл.

## 1. Raspberry Pi

1. Установите на Mac [Raspberry Pi Imager](https://www.raspberrypi.com/software/) и вставьте карту памяти.
2. Выберите Raspberry Pi 3 и систему **Raspberry Pi OS Lite (64-bit)**. 32-битная не подойдёт.
3. В настройках перед записью задайте:
   - имя компьютера: `homemesh`;
   - пользователя `pi` и пароль;
   - вход по SSH.
4. Подключите Raspberry Pi к роутеру кабелем: по Wi-Fi VPN будет медленнее и менее стабильным.
5. Через пару минут проверьте с Mac:

   ```sh
   ssh pi@homemesh.local uname -m
   ```

   Ответ должен быть `aarch64`.
6. Чтобы не вводить пароль при каждом копировании, после создания ключа (раздел 3, шаг 2) выполните `ssh-copy-id pi@homemesh.local`.

## 2. Роутер

1. Закрепите за Raspberry Pi постоянный адрес (DHCP reservation).
2. Пробросьте на него порт **UDP 51900**. Порт SSH наружу не открывайте.
3. Проверьте, что до роутера можно достучаться из интернета. Сравните внешний адрес в настройках роутера с тем, который показывает `curl -4 https://ifconfig.me` на Mac дома. Если они разные, провайдер не даёт отдельный публичный IPv4, и подключиться снаружи не получится. Некоторые провайдеры выдают такой адрес по запросу.
4. Если внешний адрес иногда меняется, понадобится имя DDNS. Часто его можно настроить прямо в роутере.
5. Запишите адреса домашней сети, например `192.168.1.0/24`. Они понадобятся для настройки Gateway. Если они такие же, как в кафе или гостинице, домашние устройства оттуда будут недоступны. Поэтому лучше выбрать редкую сеть, например `192.168.83.0/24`.

## 3. Mac

1. Установите инструменты Apple и Rust:

   ```sh
   xcode-select --install
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   Откройте новый терминал и добавьте сборку для Raspberry Pi:

   ```sh
   rustup target add aarch64-unknown-linux-musl
   ```

2. Создайте SSH-ключ, если его ещё нет, и покажите открытую часть:

   ```sh
   ssh-keygen -t ed25519
   cat ~/.ssh/id_ed25519.pub
   ```

   Добавьте её на GitHub: репозиторий `homemesh` → Settings → Deploy keys → Add deploy key, с галочкой **Allow write access**. Ключ с Windows копировать не нужно.
3. Скачайте проект и создайте ветку для Gateway:

   ```sh
   git clone git@github.com:eProgD/homemesh.git
   cd homemesh
   git switch --no-track -c gateway origin/windows-client
   cargo test
   ```

   Ветка создаётся от `windows-client`, потому что в `main` ещё нет клиента и тестового Gateway.

## 4. Проверка сборки для Raspberry Pi

В папке проекта на Mac:

```sh
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
cargo build --release --target aarch64-unknown-linux-musl --example test_gateway
scp target/aarch64-unknown-linux-musl/release/examples/test_gateway pi@homemesh.local:
ssh pi@homemesh.local ./test_gateway
```

Ожидаемый ответ: `Error: "pass the public key that the client prints"`. Он значит, что программа собрана правильно и запускается на Raspberry Pi. Настоящий Gateway будет собираться и копироваться так же.

Чтобы не повторять `export` в каждом терминале, добавьте эту строку в `~/.zshrc`.

## 5. Начало разработки

Запустите Claude Code в папке проекта на Mac и отправьте, подставив свои адреса:

> Прочитай AGENTS.md, README.md, docs/GATEWAY-SETUP.md и RFC. Сделай программу Gateway для Raspberry Pi 3: UDP-сервер вокруг `session::Gateway`, хранение ключа, файл со списком устройств, TUN-интерфейс, доступ к домашней сети и запуск через systemd. Собирай на Mac, проверяй на Raspberry Pi по SSH: `pi@homemesh.local`. Домашняя сеть: 192.168.1.0/24, DNS-сервер: 192.168.1.1. Начни с плана.

Пересылку пакетов и NAT на Raspberry Pi заранее настраивать не нужно: это часть работы над Gateway.

## 6. Подключение клиента Windows

Когда Gateway заработает:

1. Запустите клиент от имени администратора. Он покажет открытый ключ устройства, его нужно добавить в список устройств Gateway.
2. В `%APPDATA%\HomeMesh\client.toml` укажите адрес и открытый ключ Gateway. Сначала проверьте из домашней сети с адресом Raspberry Pi, например `192.168.1.50:51900`, потом через мобильный интернет с внешним адресом или именем DDNS.
