@echo off
rem Sound: an AC97 card through DirectSound, or Intel HD Audio with MIND_AUDIO_HW=hda; VirtIO network card; RDRAND for
rem the TLS and key services;
rem a VirtIO tablet, so the system's pointer follows the host's (issue 161).
rem RAM: set MIND_MEMORY=<size> (QEMU -m, default 512M); the system uses all of it, above 4 GiB too (issue 171).
if "%MIND_MEMORY%"=="" set MIND_MEMORY=512M
set SOUND_CARD=-device AC97,audiodev=snd0
if /i "%MIND_AUDIO_HW%"=="hda" set SOUND_CARD=-device intel-hda -device hda-duplex,audiodev=snd0
echo Starting MIND CORE in QEMU...

rem Look for QEMU in the standard MSYS2 folders (UCRT64 or MinGW64)
set QEMU_PATH=C:\msys64\ucrt64\bin\qemu-system-x86_64.exe
if not exist "%QEMU_PATH%" set QEMU_PATH=C:\msys64\mingw64\bin\qemu-system-x86_64.exe

if not exist "%QEMU_PATH%" (
    echo ERROR: QEMU not found in C:\msys64!
    echo Check where MSYS2 was installed.
    pause
    exit /b
)

"%QEMU_PATH%" -bios OVMF.fd -drive format=raw,file=fat:rw:usb_root -m %MIND_MEMORY% -smp 4,sockets=1,cores=4,threads=1 -serial stdio -rtc base=localtime -cpu qemu64,+rdrand -audiodev dsound,id=snd0 %SOUND_CARD% -nic user,model=virtio-net-pci -device virtio-tablet-pci
