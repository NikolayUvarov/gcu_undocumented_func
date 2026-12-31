# Новая машина для гейта: что подготовить и как передать

**Версия:** 1.0 (2026-12-31) · English: [effector-new-machine.md](effector-new-machine.md) · **Владелец:** трек ядра (`KRN`) · **Служит:** MC-12.1, MC-12.9

Для того, кто готовит компьютер к прогонам гейта: человека или агента, которому его поручил сопровождающий. Цель — состояние, в котором работает `x32-128`: пользователь `gater` без прав root, и агент Effector запущен его собственной службой. Остальное делает сессия ядра (раздел 7). Как машинами пользуются, описано в [effector_RU.md](effector_RU.md).

**Насколько это проверено:** сценарий установки подготовил три машины с Ubuntu 24.04. Пользователь, служба и группы — как на `x32-128`, прочитано там 2026-12-31. Целиком по этой странице новую машину ещё не готовили, поэтому сообщайте, если что-то не сходится.

**Правила для того, кто готовит:**
- Права root нужны только на самой этой машине. Ничего другого в сети не меняйте.
- Ключи, пароли и токены не попадают ни в отчёт, ни в задачи, ни в коммиты.
- Не запускайте там сборки проекта и гейты и не добавляйте машину в пул.
- Если шаг не удался, остановитесь и пришлите его вывод. Не обходите ошибку другой версией пакета.

## 1. Машина

| Что | Нужно | Почему |
|---|---|---|
| Процессор | x86-64, от 8 потоков; лучше 16 и больше | группа QEMU занимает четыре потока, одна из групп — шестнадцать |
| Память | от 32 ГБ; при 16 потоках и больше — 64 ГБ | сборка 170 программ рядом с гостевыми системами |
| Диск | SSD или NVMe, от 250 ГБ свободно на самой системной файловой системе; лучше 500 ГБ | одна дорожка занимает 45 ГБ: 22 в клоне и 21–26 во временном каталоге (x32-128, 2026-12-31) |
| Сеть | проводная | по ней запускаются и отслеживаются многочасовые прогоны |
| Вид | система прямо на машине: не WSL2 и не виртуальная машина | под WSL2 часы гостя расходятся с часами хоста (000-KRN-0296) |

**В прошивке (BIOS):**
- виртуализация включена (VT-x или AMD-V), чтобы был `/dev/kvm`;
- частоты и пределы мощности заводские, без разгона. Один i9-13900K здесь ломал компиляторы под нагрузкой (2026-10-26);
- после отключения питания машина включается сама;
- загрузка по сети выключена.

## 2. Система

- **Ubuntu Server 24.04 LTS, x86-64.** Это система CI: QEMU 8.2.2, OVMF и AAVMF 2024.02, swtpm 0.7.3, Python 3.12, g++ 13. Не 22.04: там QEMU приходится собирать. Не 26.04: её профиль AppArmor не даёт `swtpm` работать в некоторых каталогах (000-KRN-0439). Не настольная редакция: она засыпает, а её `systemd-oomd` может завершить сборку.
- **Одна файловая система ext4** для `/`, `/home`, `/tmp` и `/var/tmp`. `/tmp` остаётся на диске, не в памяти. **Обратите внимание на установщик:** с LVM Ubuntu Server отдаёт `/` только часть диска, на большом — 100 ГБ. Отдайте весь диск или расширьте раздел потом.
- **После перезагрузки всё поднимается само:** без пароля к диску и без ручного подключения. Домашний каталог `gater` лежит на системном диске.
- **Своё имя хоста.** Оно войдёт в имя машины в Effector.

**Никогда не засыпает и не перезагружается сама,** от root:

```bash
systemctl mask sleep.target suspend.target hibernate.target hybrid-sleep.target
timedatectl set-ntp true
printf 'Unattended-Upgrade::Automatic-Reboot "false";\n' > /etc/apt/apt.conf.d/52mind-no-reboot
mkdir -p /etc/needrestart/conf.d && echo "\$nrconf{restart} = 'l';" > /etc/needrestart/conf.d/50-mind.conf
```

Последняя строка не даёт обновлению перезапустить агента посреди прогона.

## 3. Пользователь `gater`

| Настройка | Значение |
|---|---|
| Имя, оболочка | `gater`, `/bin/bash` |
| Домашний каталог | `/home/gater`, настоящий каталог на системном диске, права 750 |
| Группы | своя и `kvm`. **Не** `sudo`, `adm`, `docker`, `libvirt` |
| Пароль | нет (вход по паролю закрыт) |
| Lingering | включён, чтобы его службы работали без входа в систему |

```bash
useradd -m -s /bin/bash gater
chmod 750 /home/gater
usermod -aG kvm gater
loginctl enable-linger gater
```

## 4. Пакеты и Rust

```bash
apt-get update && apt-get install -y git ca-certificates
runuser -u gater -- git clone https://github.com/NikolayUvarov/gcu_undocumented_func /home/gater/setup-clone
NEEDRESTART_SUSPEND=1 /home/gater/setup-clone/scripts/setup_build_env.sh gater /home/gater/setup-clone
apt-get install -y --no-install-recommends g++-aarch64-linux-gnu ffmpeg rsync smartmontools stress-ng
apt-mark hold qemu-system-x86 qemu-system-arm qemu-utils ovmf qemu-efi-aarch64 swtpm swtpm-tools
```

- Сценарий ставит QEMU, прошивки, `swtpm`, Java, инструменты Secure Boot и `openssh-server`, а для `gater` — `rustup` с версией Rust, закреплённой в репозитории. Он ничего не перезагружает, запускать его можно повторно. Последней строкой должно быть `>>> Ready: …`.
- **Того, что ставит предпоследняя команда, в сценарии нет.** Сборке aarch64 нужен `aarch64-linux-gnu-g++`. Без `ffmpeg` проверки камеры пропускают часть работы и всё равно считаются пройденными.
- **`apt-mark hold`** не даёт автоматическому обновлению сменить QEMU или прошивку посреди гейта. К ним привязаны доказательства (MC-12.9), поэтому они меняются только намеренно. Остальные пакеты по-прежнему получают обновления безопасности.
- **Без прокси** для `gater`. Если он необходим, задайте и `NO_PROXY=127.0.0.1,localhost,::1`: тесты поднимают серверы на самой машине.
- **По HTTPS доступны:** `github.com`, `crates.io`, `index.crates.io`, `static.crates.io`, `static.rust-lang.org`, архивы Ubuntu и сервер Effector.

## 5. Агент Effector

Установщик и регистрацию даёт сопровождающий. Агент ставится **от имени `gater`, в пользовательском режиме,** не от root:

| Настройка | Значение |
|---|---|
| Служба | `~gater/.config/systemd/user/ConfigAgent.service`, включена; `Restart=always` |
| Запуск | `agent -service --userspace` из `~gater/.local/share/ConfigAgent` |
| Версия | та, что сообщает `renewable_execution_timeout: true` (1.2.0.112 или новее) |
| `parallel_limit` на странице Agents | 2 для 8 потоков, 3 для 12, 4 для 16 и больше |

Посмотреть службу от root: `systemctl --user -M gater@ status ConfigAgent`.

Один раз перезагрузите машину. Через несколько минут агент должен снова быть в сети, хотя никто не входил в систему.

## 6. Час нагрузки перед передачей

Две машины отказывали только под нагрузкой: i9-13900K и `dev-ubuntu26`, у которого диск через 12 минут терял питание. Поэтому, от root и без другой работы на машине:

```bash
D=$(lsblk -nslo NAME,TYPE "$(findmnt -no SOURCE /)" | awk '$2 == "disk" {print $1; exit}'); echo "disk: $D"
smartctl -a /dev/$D > /root/smart-before.txt
BEGUN=$(date '+%F %T')
head -c 4G /dev/urandom > /dev/shm/load.src
stress-ng --cpu 0 --vm 2 --vm-bytes 50% --verify --metrics-brief --timeout 60m & LOAD=$!
while kill -0 $LOAD 2>/dev/null; do
    cp /dev/shm/load.src /var/tmp/load.bin && sync /var/tmp/load.bin && echo 1 > /proc/sys/vm/drop_caches && cmp /dev/shm/load.src /var/tmp/load.bin || echo "DISK FAULT at $(date)"
    sleep 60
done
wait $LOAD; echo "stress-ng ended with $?"
rm -f /dev/shm/load.src /var/tmp/load.bin
smartctl -a /dev/$D > /root/smart-after.txt
diff /root/smart-before.txt /root/smart-after.txt
journalctl -k --since "$BEGUN" | grep -iE "mce|hardware error|ata[0-9]+.*(error|reset|down)|nvme.*(timeout|reset)|I/O error|segfault|thermal|throttl"
```

Всего записывается около 200 ГБ. **Хорошо:** нет строк `DISK FAULT`, `stress-ng` закончился с 0, последняя команда не вывела ничего, кроме разве что строк о снижении частоты, и не выросло ни число ошибок, ни число включений питания, ни число переназначенных секторов. **Всё остальное** идёт в отчёт как есть, и машина не передаётся.

## 7. Отчёт

Выполните от имени `gater` и пришлите вывод вместе с результатами раздела 6 сопровождающему:

```bash
. /etc/os-release; echo "$PRETTY_NAME $(uname -r) $(hostname)"
lscpu | grep -E "Model name|^CPU\(s\)|Virtualization"; free -g | sed -n 2p; df -hT / /home /tmp
id; stat -c '%a %U %n' /home/gater; ls /var/lib/systemd/linger; sudo -n true 2>&1 | head -1
test -r /dev/kvm -a -w /dev/kvm && echo "kvm: yes" || echo "kvm: NO"
timedatectl show -p NTPSynchronized; systemctl is-enabled sleep.target suspend.target
qemu-system-x86_64 --version | head -1; swtpm --version | head -1; python3 --version; java -version 2>&1 | head -1
aarch64-linux-gnu-g++ --version | head -1; ffmpeg -version | head -1; ls /usr/share/ovmf/OVMF.fd /usr/share/AAVMF/AAVMF_CODE.fd
. ~/.cargo/env; cd ~/setup-clone && rustup show active-toolchain
systemctl --user is-active ConfigAgent; systemctl --user is-enabled ConfigAgent
```

И словами: ID машины в Effector, `parallel_limit`, кто ещё пользуется машиной и можно ли занимать её круглосуточно.

**Затем сессия ядра** измеряет там сборку и одну группу, добавляет дорожки машины в гейт, вносит её в [effector_RU.md](effector_RU.md) и оповещает треки. До этого ни один трек туда ничего не отправляет.
