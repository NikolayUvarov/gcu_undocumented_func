# A program of your own, in a signed package

**Version:** 1.0 (2026-12-30) · **Issue:** [205-UPD-0068](../../issues/205-UPD-0068-an-outside-aarch64-package-on-the-a733.md) · **Русский:** [outside-package_RU.md](outside-package_RU.md) · **Constitution:** MC-3.3, MC-3.11, MC-9.2, MC-9.4, MC-12.1

This page is for a team that builds a program outside this repository and wants it on a machine with MIND Core. It goes from an empty directory to an installed, running package, and back.

- **The commands are checked.** The `package` suite of `tests/qemu_smoke.py` takes every `sh` block below, runs them in order in an empty directory, and starts the result in QEMU. Only the clone is replaced, by the tree under test, and `CARD` by the test's disk.
- **What a native program can use** is on its own page, [native-port.md](native-port.md).
- **Nothing is stable yet.** Before the first release a program works only on the ABI it was built for ([section 7](#7-when-it-does-not-run)).

## 1. What you need

- Linux with `git`, `python3` and `rustup`. The compiler is fetched by `rustup` as `rust-toolchain.toml` names it. No C compiler and no other library.
- The commit your machine's release was built from. The machine says it at boot: `[INIT] BUILD: BRANCH …, COMMIT …` (the shell's `dmesg -s init`). Check that commit out after the clone.

## 2. Build

The example starts from `skeleton`, the smallest native program. Everything stays in one directory: the clone in `mind/`, your program beside it.

```sh
git clone https://github.com/NikolayUvarov/gcu_undocumented_func mind
cp -r mind/rust-toolchain.toml mind/.cargo .
mkdir recorder
cp -r mind/skeleton/Cargo.toml mind/skeleton/.cargo mind/skeleton/linker.ld mind/skeleton/src recorder/
sed -i 's|^name = "skeleton"|name = "recorder"|; s|"../libmind"|"../mind/libmind"|' recorder/Cargo.toml
```

- **`.cargo` is copied twice.** The one beside `recorder/` holds a linker option every aarch64 program needs (the Cortex-A53's erratum 843419). The one inside it says how a program is linked.
- **`linker.ld`** keeps the note with what your program asks for. Without it the machine lends the program nothing.

```sh
ARCH=aarch64 TARGET=aarch64-unknown-none-softfloat
(cd recorder && cargo build --release --target $TARGET)
mkdir package
cp recorder/target/$TARGET/release/recorder package/recorder.elf
```

For a PC: `ARCH=x86_64 TARGET=x86_64-unknown-none`.

## 3. Your key

A package is signed with an Ed25519 key of yours. The machine's owner says which keys it trusts, and for which names.

```sh
(umask 077; python3 -c 'import secrets; print(secrets.token_hex(32))' > recorder.key)
export MIND_APP_KEY=$PWD/recorder.key
PUBLIC=$(python3 mind/scripts/app_package.py --public recorder.key)
```

- **Keep `recorder.key` to yourself** and outside any repository. Whoever has it can sign in your name.
- **`$PUBLIC`** is what you give to the owner.
- **Without `MIND_APP_KEY`** the tool signs with a test key that anyone can use. No machine should trust it.

## 4. Sign and pack

The arguments are the directory, the application's name, its version (a whole number from 1), the architecture, and the oldest release it runs on (0: any).

```sh
python3 mind/scripts/app_package.py build package recorder 1 $ARCH 0
python3 mind/scripts/app_package.py zip recorder-1.zip package
```

- **`build`** writes `MANIFEST` and `MANIFEST.SIG` into the directory. It signs nothing the machine would not run: a program for another architecture, a program for Linux, one without MIND's entry, one that asks for more than a package can carry. A file of that kind that you only carry along is named with `--data PATH`.
- **`zip`** makes the archive for the Effector server. Give it one directory for each architecture.
- **File names** are lower-case: `a-z`, `0-9`, `.`, `_`, `-` and `/`.

The next version is the same two commands with a higher number:

```sh
cp -r package package-2
echo "what is new in version 2" > package-2/news.txt
python3 mind/scripts/app_package.py build package-2 recorder 2 $ARCH 0
python3 mind/scripts/app_package.py zip recorder-2.zip package-2
```

## 5. Install

### By hand, onto the disk

With the machine off and its boot volume mounted on your computer at `$CARD`:

```sh
CARD=${CARD:-/media/$USER/MIND}
mkdir -p $CARD/data/apps/recorder $CARD/data/effector
cp -r package $CARD/data/apps/recorder/1
echo 1 > $CARD/data/apps/recorder/current
[ -e $CARD/data/effector/policy ] || echo "effector-policy 1" > $CARD/data/effector/policy
printf 'packages on\npackage-key recorder %s\n' $PUBLIC >> $CARD/data/effector/policy
```

- **The last two lines are the owner's decision,** not the developer's: they say that this machine trusts your key for the name `recorder` ([the policy](../effector/policy.md)). `packages on` may stand in the file once.
- **On a running machine** the owner says the same in the shell: `effector policy allow packages on`, then `effector policy allow package-key recorder <key>`.

### Through an Effector server

The server sends the archive with its `deploy` command, whose text names the archive's size and SHA-256 as `zip` printed them:

```text
mind-package-1:install:recorder-1.zip:<bytes>:<sha256>
```

- **An update** is `reinstall` with the higher version. The version before stays on the disk, and does not run.
- **A removal** is `deinstall` with the archive of the installed application.
- **The policy** must also say `max-bytes`, when the archive is larger than 16 MiB.
- Every answer is one line: `installed recorder 2 aarch64 2 <manifest's SHA-256>`, or `refused CODE: why`.

## 6. Run, stop, step back

In the machine's shell:

```text
run data/apps/recorder/recorder.elf 600 &      STARTED PID=<n>
logs <n>                                       what it printed
kill <n>                                       it ends at once, with no notice to it
run data/apps/recorder/recorder.elf 5          in the console: Esc or Ctrl+C stops it
```

- **What it was given.** The first lines of `skeleton` say it for each grant: `LENT` or `NOT LENT (REFUSED, OR NO SUCH SERVICE)`. The shell says why, for example `NETWORK FOR recorder/recorder: NoPolicy` when `netpolicy.txt` has no line for the program. In that file a packaged program is named by its application and its file, `recorder/recorder`.
- **The manifest grants nothing.** It lists what the program asks for, so that the owner can read it before anything runs. A program that asks for more than its line does not start.
- **One step back.** An older version is refused (`older`) while a newer one is installed. Remove the application first, then install the older archive. Files your program keeps elsewhere are not touched.

## 7. When it does not run

The tool, the gateway and the loader each say why. The loader's reasons are in `dmesg -s loader`, the gateway's in `dmesg -s effector_gw`.

| You see | What it means |
|---|---|
| `NOT SIGNED: … asks for /lib/ld-linux-aarch64.so.1` | A Linux program. Build it for `aarch64-unknown-none-softfloat` with `libmind`. |
| `NOT SIGNED: … second word` | It asks for something a package cannot carry yet, such as a worker (`more::WORKER`). |
| `refused denied` | The owner's policy has no `packages on`, or no `package-key` for the name. |
| `refused signature` | Signed with another key than the policy trusts for the name. |
| `refused digest` | The archive or a file in it changed after it was signed. |
| `refused arch` | The archive has nothing for this machine's architecture. |
| `refused older` | Not above the installed version. |
| `NOT RUN: NOT AS ITS MANIFEST LISTS IT` | The program on the disk changed after it was installed. |
| `NOT RUN: A PROGRAM FOR ANOTHER SYSTEM, WHICH ASKS FOR …` | A Linux program that another tool signed. |
| `NOT RUN: NOT THE CURRENT VERSION` | `current` names another version. |
| `ABI MISMATCH: PROGRAM a KERNEL b` | Built from another commit than the machine's release. Build it again from that one. |

## 8. What stays after a restart

| | Installed system (a disk or a card) | Live boot |
|---|---|---|
| The package and the policy | stay | the boot volume is a read-only copy in memory: a package has to be on it before the start, and an install into `data/apps/` cannot be written |
| Its own directory, `REQUEST_OWN` | stays | not lent: the boot volume cannot be written |
| Its secrets, `REQUEST_SECRETS` | stay, sealed under the machine's device key | in memory, gone at the restart |
| `ram:` | gone | gone |

The Live column is read from the services' code. The suite runs an installed system only.

## 9. For licences

MIND Core has no licensing of its own. What a program can build one on:

- **A secret of its own: yes.** `REQUEST_SECRETS` gives it up to 16 secrets that no other program reads ([`idl/keystore.wit`](../../idl/keystore.wit) 1.4). They are tied to the program's file name, not to the key that signed it.
- **An identity of the machine: no.** The machine has a device key, but no program is lent its public half. A program can make a random number at its first start and keep it as a secret: that identifies this installation, not the hardware.
- **Against copying: no.** Whoever has the disk can copy everything on it, and only a TPM keeps the secrets from opening elsewhere.
