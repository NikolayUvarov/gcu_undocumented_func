# Measuring a network when the bench's server is in WSL and on Wi-Fi

Found on the night to 2027-01-01 while the Orange Pi 4 Pro's radio and wired card were measured with `netbench` (205-NET-0146, 205-NET-0149, 205-DRV-0193 to 0198). The server ran in WSL 2 on a Windows 11 computer with `networkingMode=mirrored`. That computer's only link was its Wi-Fi card; its Ethernet port had no cable.

## What it does to the figures

- **A transfer over the board's Wi-Fi crosses the air twice** if both are on the same access point: the board to the access point, and the access point to the server. A speed measured this way is the speed of the whole path. It is a lower bound of what the board's radio can do, not its speed.
- **The board's wired runs cross the air once.** They gave 8900 to 11100 KiB/s on a link of 100 Mbit/s, so the server's own Wi-Fi was no limit there. At 3000 to 4000 KiB/s it can be one: this was not measured.
- Two images are still comparable when they run one after another and the channel is the same. One evening's figures do not carry over to another evening.

## Transfers cut short that were not the board's fault

Some downloads stopped for seconds or ended with a reset, and for a while the board's driver was suspected. The times told otherwise:

| Board log, UTC | Windows' System log, event 291, UTC |
|---|---|
| 22:04:32 a transfer stops | 22:04:38, 22:04:41 |
| 22:09:35 the same | 22:09:25, 22:09:30, 22:09:35, 22:09:41 |
| 22:38:33 to 22:38:43 the same | 22:38:33, 22:38:43 |

- **WSL lost its network for some seconds.** Event 291 comes from `Microsoft-Windows-Hyper-V-VmSwitch` and ends with `Reason: NIC connect`: a virtual card was connected to the switch again. At the same moments WSL's kernel log says `CheckConnection: connect() failed: 101`, which is "network is unreachable", and a server thread in WSL ended with that same error.
- **The computer's Wi-Fi did not drop.** The log `Microsoft-Windows-WLAN-AutoConfig/Operational` has no disconnection in the whole night. The first reading of these events, "the computer left its Wi-Fi", was wrong and is corrected here.
- There were 25 such moments between 22:04 and 22:51 UTC, and none in the 85 minutes after. Why the virtual card is connected again is not known.
- To look: `Get-WinEvent -FilterHashtable @{LogName='System'; Id=291}` in PowerShell and `dmesg -T` in WSL. Both give local times.
- **Look there first when a transfer is cut and the board's own log says nothing.** A server under Windows itself, or on a Linux machine, would not have this fault; neither was tried.

One more trap came from the same outage. The server's thread for datagrams ended with `Network is unreachable`, while its TCP side went on. The next image then waited a second for each of 500 datagrams, two times over, and ran out of its time before its last part. A bench server has to catch `OSError` around every receive and send and go on.

## What gave figures that could be compared

- **The quickest of 50 pings** tells a change of the software from a change of the air. The mean follows the air.
- **Variants in one boot.** The bench stack took its send buffer from the server's port (8724 to 8728, five servers). So five variants met the same air within a minute and no image had to be changed.
- **Ways that change every 20 s in one boot**, each way coming back 15 times, for the wired card. The spread of one way is then seen beside the difference between two.
- **The channel written down with every figure.** One evening's hour at 2.4 GHz was first reported as 5 GHz, because the board had chosen the other band by itself.
- Three rounds of a wall-clock bench prove nothing. Ten rounds took back a gain of 13 to 20 % that three had shown.

## Sources

Board logs by SHA-256: RI22 `1dbc9a12…`, RI23 `8968a0b4…`, RI26 `aa0ef6e9…`, kept on the maintainer's computer, since they hold addresses of the local network. The Windows System log of the same computer. Nothing here comes from a document of somebody else.
