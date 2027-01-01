//! Host tests of the shell console's lines (shell/src/ring.rs): wrapping, the input line's positions, truncation, the
//! scrollback, and a console that follows its window's size (211-APP-0040); what the shell takes from a client of its
//! commands (shell/src/clients.rs, 211-APP-0044); `>`, `>>`, `<` and `|` (shell/src/redirect.rs, pipe.rs, 000-APP-0074); the lines on
//! the way to the first frame (shell/src/start.rs, 000-APP-0075); a safe start told from the boot's log
//! (shell/src/safe.rs, 000-APP-0086); `netstat`'s rows (shell/src/netstat.rs, 000-APP-0031); `ping`'s options and
//! tally (shell/src/ping.rs, 000-APP-0095); `update`'s line and text (shell/src/updates.rs, 351-APP-0029); the badges of
//! `nnd`'s clients (shell/src/nnclients.rs, 262-APP-0112); a program's question about a flow (shell/src/flowask.rs,
//! 000-APP-0120); a console program's secret line (shell/src/secret.rs, 000-APP-0126); `nn run`'s rows (shell/src/nnrows.rs, 262-APP-0112); `volume`, `mic` and data/sound.conf (shell/src/sound.rs,
//! 000-APP-0076, 000-APP-0077); keystore's passphrase typed at the console (shell/src/passphrase.rs, 308-APP-0130);
//! `install`'s words (shell/src/installer.rs, 352-APP-0157); `screen second` and data/displays.txt (shell/src/screens.rs,
//! 213-APP-0158); wm at each boot from data/wm.conf (shell/src/desktop.rs, 000-APP-0178).
#![allow(dead_code)]
extern crate alloc;
#[path = "../shell/src/ring.rs"]
mod ring;
#[path = "../shell/src/redirect.rs"]
mod redirect;
#[path = "../shell/src/clients.rs"]
mod clients;
#[path = "../shell/src/mapp.rs"]
mod mapp;
#[path = "../shell/src/domainrun.rs"]
mod domainrun;
#[path = "../shell/src/start.rs"]
mod start;
#[path = "../shell/src/safe.rs"]
mod safe;
#[path = "../shell/src/netstat.rs"]
mod netstat;
#[path = "../shell/src/ping.rs"]
mod ping;
#[path = "../shell/src/modes.rs"]
mod modes;
#[path = "../shell/src/policyedit.rs"]
mod policyedit;
#[path = "../shell/src/effstatus.rs"]
mod effstatus;
#[path = "../shell/src/grantterm.rs"]
mod grantterm;
#[path = "../libmind/src/effector/policy.rs"]
mod policy;
#[path = "../shell/src/pick.rs"]
mod pick;
#[path = "../shell/src/pipe.rs"]
mod pipe;
#[path = "../shell/src/updates.rs"]
mod updates;
#[path = "../shell/src/consent.rs"]
mod consent;
#[path = "../shell/src/off.rs"]
mod off;
#[path = "../shell/src/found.rs"]
mod found;
#[path = "../shell/src/nnclients.rs"]
mod nnclients;
#[path = "../shell/src/flowask.rs"]
mod flowask;
#[path = "../shell/src/named.rs"]
mod named;
#[path = "../shell/src/hostname.rs"]
mod hostname;
#[path = "../shell/src/scope.rs"]
mod scope;
#[path = "../shell/src/proxymode.rs"]
mod proxymode;
#[path = "../netpolicy/src/mode.rs"]
mod netmode;
#[path = "../shell/src/wifilend.rs"]
mod wifilend;
#[path = "../shell/src/secret.rs"]
mod secret;
#[path = "../shell/src/passphrase.rs"]
mod passphrase;
#[path = "../shell/src/voiceconf.rs"]
mod voiceconf;
#[path = "../shell/src/nnrows.rs"]
mod nnrows;
#[path = "../shell/src/sound.rs"]
mod sound;
#[path = "../shell/src/installer.rs"]
mod installer;
#[path = "../shell/src/screens.rs"]
mod screens;
#[path = "../shell/src/desktop.rs"]
mod desktop;
#[path = "../shell/src/waits.rs"]
mod waits;
use ring::{Position, Ring, LINES};

fn ring(stride: usize, cols: usize, rows: usize) -> Ring<Vec<u32>> { Ring::new(vec![0; LINES * stride], stride, cols, rows) }

fn write(ring: &mut Ring<Vec<u32>>, text: &str) { for ch in text.chars() { ring.put(ch); } }

// Line `line` as text, `width` characters of it, without trailing spaces.
fn line(ring: &mut Ring<Vec<u32>>, line: u64, width: usize) -> String {
    ring.row(line)[..width].iter().map(|&c| char::from_u32(c).unwrap()).collect::<String>().trim_end().to_string()
}

// The lines on view, each `width` characters.
fn view(ring: &mut Ring<Vec<u32>>, width: usize) -> Vec<String> {
    let (top, bottom) = ring.view();
    (top..=bottom).map(|l| line(ring, l, width)).collect()
}

#[test]
fn lines_wrap_at_the_width_and_the_input_line_is_found() {
    let mut r = ring(10, 10, 4);
    write(&mut r, "MIND> ");
    let prompt = r.position();
    assert_eq!(prompt, Position { line: 0, col: 6 });
    write(&mut r, "abcdefgh");
    assert_eq!(view(&mut r, 10), ["MIND> abcd", "efgh"]);
    // The cursor after 4 characters sits at the end of the full line; after 5 on the next one.
    assert_eq!(r.offset(prompt, 4), Position { line: 0, col: 10 });
    assert_eq!(r.offset(prompt, 5), Position { line: 1, col: 1 });
    // The input line redrawn: everything after the prompt goes.
    r.truncate(prompt);
    assert_eq!(view(&mut r, 10), ["MIND>"]);
    assert_eq!(r.position(), prompt);
    // \r: what comes next overwrites the line; a step back clears a character.
    write(&mut r, "\nfirst\rFI\x08");
    assert_eq!(line(&mut r, 1, 10), "F rst");
}

#[test]
fn the_scrollback_keeps_its_lines_and_scrolls_by_pages() {
    let mut r = ring(8, 8, 5);
    for n in 0..LINES + 20 { write(&mut r, &format!("{}\n", n)); }
    // The newest lines on view, the last one being written; the oldest dropped.
    assert_eq!(view(&mut r, 8), [(LINES + 16).to_string(), (LINES + 17).to_string(), (LINES + 18).to_string(), (LINES + 19).to_string(), String::new()]);
    r.scroll(true);
    assert_eq!(r.back(), 4);
    for _ in 0..200 { r.scroll(true); }
    assert_eq!(r.back(), LINES - 5, "no further back than the oldest line kept");
    assert_eq!(view(&mut r, 8)[0], "21");
    assert!(r.unscroll() && !r.unscroll());
    r.clear();
    assert_eq!(view(&mut r, 8), [""]);
}

#[test]
fn a_console_in_a_window_follows_its_size() {
    // Room for 20 columns; the window starts 12 wide and 3 high.
    let mut r = ring(20, 12, 3);
    write(&mut r, "0123456789AB\nline two\nMIND> ");
    assert_eq!(view(&mut r, 12), ["0123456789AB", "line two", "MIND>"]);
    r.mark = r.position();
    // Narrower: what was written wraps there, as new text does, and the input line is found (000-APP-0379).
    r.resize(6, 6);
    assert_eq!(view(&mut r, 6), ["012345", "6789AB", "line t", "wo", "MIND>"]);
    assert_eq!((r.mark, r.position()), (Position { line: 4, col: 6 }, Position { line: 4, col: 6 }));
    write(&mut r, "abcdef");
    assert_eq!(view(&mut r, 6)[4..], ["MIND>", "abcdef"]);
    // Wider: each line whole again.
    r.resize(16, 6);
    assert_eq!(view(&mut r, 16), ["0123456789AB", "line two", "MIND> abcdef"]);
    write(&mut r, "ghijklmnopqrstuv");
    assert_eq!(view(&mut r, 16)[2..], ["MIND> abcdefghij", "klmnopqrstuv"]);
    let mark = r.mark;
    r.truncate(mark);
    assert_eq!(view(&mut r, 16), ["0123456789AB", "line two", "MIND>"]);
    // Never wider than its room; a new size shows the newest lines.
    r.scroll(true);
    r.resize(40, 2);
    assert_eq!((r.cols, r.rows, r.back()), (20, 2, 0));
}

// Texts of any lines, at any widths one after another: as if written at the last one. The input line stays where it is
// in the text, and what is typed there and after a `\r` lands at the same place.
#[test]
fn lines_laid_out_anew_are_as_if_written_there() {
    let mut dice = 88172645463325252u64;
    let mut roll = |sides: usize| { dice ^= dice << 13; dice ^= dice >> 7; dice ^= dice << 17; (dice >> 20) as usize % sides };
    for round in 0..4000 {
        let stride = 1 + roll(24);
        let mut lines: Vec<String> = (0..roll(12)).map(|_| (0..roll(60)).map(|at| if at % 9 == 7 { ' ' } else { char::from(b'a' + roll(26) as u8) }).collect::<String>().trim_end().to_string()).collect();
        if round % 50 == 0 { for n in 0..LINES + 30 { lines.push(format!("{n} {}", "x".repeat(roll(50)))); } }
        let before: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let (typed, back) = ("typed ".repeat(roll(6)), roll(3) == 0);
        let typed = typed.trim_end();
        let widths: Vec<usize> = (0..1 + roll(5)).map(|_| 1 + roll(stride)).collect();
        let written = |r: &mut Ring<Vec<u32>>| { write(r, &before); write(r, "MIND> "); r.mark = r.position(); write(r, typed); };
        let mut one = ring(stride, 1 + widths[0] % stride, 5);
        written(&mut one);
        for &width in &widths { one.resize(width, 1 + roll(9)); }
        let last = *widths.last().unwrap();
        let mut other = ring(stride, last, one.rows);
        written(&mut other);
        if back { write(&mut one, "\rAGAIN"); write(&mut other, "\rAGAIN"); } else { write(&mut one, " more"); write(&mut other, " more"); }
        // The two number their lines from others: what is told apart is the view and the places from its end.
        let from_end = |r: &Ring<Vec<u32>>, at: Position| (r.position().line - at.line, at.col);
        assert_eq!(view(&mut one, last), view(&mut other, last), "round {round}: {widths:?} of {stride}");
        assert_eq!((from_end(&one, one.mark), one.position().col), (from_end(&other, other.mark), other.position().col), "round {round}: {widths:?} of {stride}");
        for r in [&mut one, &mut other] { let mark = r.mark; r.truncate(mark); write(r, "new"); }
        assert_eq!(view(&mut one, last), view(&mut other, last), "round {round}: the input line, {widths:?} of {stride}");
    }
}

#[test]
fn a_client_gets_the_observing_commands_at_once_and_asks_for_the_others() {
    use clients::{taken_by, Client, Taken};
    let taken = |line: &str| taken_by(line, Client::Program);
    // At once: what system information gives any program that asks for it.
    for line in ["ps", " QUOTAS ", "free", "ip", "netgrants", "date", "netpolicy", "sync", "endpoints"] { assert_eq!(taken(line), Taken::Now, "{}", line); }
    // The levels and the screens' places, which wm's Settings set (000-APP-0076, 177-APP-0094): they change no authority.
    for line in ["volume 40", "mic boost on", "screen", "screen place HDMI-A-1 left-of DP-2 end"] { assert_eq!(taken(line), Taken::Now, "{}", line); }
    assert_eq!(taken("screen place HDMI-A-1 left-of DP-2 > data/x.txt"), Taken::Asked, "a file written in the shell's name is asked");
    // What a command or program does (000-APP-0054): text only.
    for line in ["help kill", "help", "HELP fm"] { assert_eq!(taken(line), Taken::Now, "{}", line); }
    // In the shell's window once the user agrees there: what changes the machine or reaches beyond it, and a script by its
    // file (fm's Enter, 000-APP-0067).
    for line in ["kill 7", "reboot", "reboot -f", "poweroff", "shutdown -f", "stop", "budget 7 5 10", "netrevoke fetch", "netpolicy add allow x", "date set 2026-10-10 12:00",
                 "logs 7", "stat caps 7", "pmap 7", "caps 3", "logger hello", "ping ya.ru", "nslookup ya.ru", "fetch ya.ru /", "https ya.ru",
                 "msh /diag/quick.msh", "msh ram:x.msh", "run /data/a.mapp", "run ram:A.MAPP --tui"] { assert_eq!(taken(line), Taken::Asked, "{}", line); }
    // The screen's own commands, code typed for msh, programs and statements are refused.
    for line in ["fg 1", "boot", "keymap ru", "screenshot", "voice on", "msh -c \"print(1)\"", "msh --check x.msh", "msh x.msh a", "msh", "run fm", "run", "run a.elf --tui", "run a.mapp --dir d=data:rw", "run a.mapp --tui b", "run -d 3 a.mapp", "run --tui a.mapp", "run fm a.mapp", "fm", "caps", "let x = 1", "clear", "", "kill7", "date 1",
                 "mode", "mode maintenance on"] { assert_eq!(taken(line), Taken::Refused, "{:?}", line); }
}

// 105000-APP-0370: a portable package's line for `mindvm`, and what it is lent for it.
#[test]
fn a_package_is_lent_what_its_line_names() {
    use mapp::{from_program, launch, named, Launch};
    for word in ["a.mapp", "data/x/A.MAPP", "ram:b.mapp"] { assert!(named(word.as_bytes()), "{}", word); }
    for word in [".mapp", "data/.mapp", "a.mapp/", "mapp", "a.elf", "", "a.mappx"] { assert!(!named(word.as_bytes()), "{:?}", word); }
    // As the shell makes a path full in `data/work`.
    let full = |word: &str| if word.contains(':') || word.starts_with('/') { String::from(word) } else { format!("data/work/{}", word) };
    let of = |path: &str, words: &str| launch(path, words, full);
    let plain = |args: &str, path: &str| Launch { args: args.into(), path: path.into(), alone: true, store: false };
    // Nothing named: the package's directory to read, and the package as a name in it.
    assert_eq!(of("data/work/a.mapp", ""), plain("run a.mapp", "data/work/a.mapp"));
    assert_eq!(of("a.mapp", "--tui  --fuel 9"), plain("run a.mapp --tui --fuel 9", "a.mapp"));
    assert_eq!(of("ram:a.mapp", ""), plain("run ram:a.mapp", "ram:a.mapp"));
    assert_eq!(of("ram:x/y/a.mapp", "--tui"), plain("run ram:a.mapp --tui", "ram:x/y/a.mapp"));
    // The package's own words after `--` name nothing, whatever they look like.
    assert_eq!(of("ram:a.mapp", "one -- --dir d=data:rw --store s --ppm x"), plain("run ram:a.mapp one -- --dir d=data:rw --store s --ppm x", "ram:a.mapp"));
    // The value of an option is no option.
    assert_eq!(of("ram:a.mapp", "--pubkey --dir --build-key --store"), plain("run ram:a.mapp --pubkey --dir --build-key --store", "ram:a.mapp"));
    // Directories and files named, made full from the current one: the user's files, and the block store only for `--store`.
    let got = of("data/work/a.mapp", "--dir docs=docs:ro --dir out=ram:out:rw --dir all=/data --ppm p.ppm --tui");
    assert_eq!(got, Launch { alone: false, ..plain("run data/work/a.mapp --dir docs=data/work/docs:ro --dir out=ram:out:rw --dir all=/data --ppm data/work/p.ppm --tui", "data/work/a.mapp") });
    assert_eq!(of("a.mapp", "--aot --aot-cache c.maot"), Launch { alone: false, ..plain("run a.mapp --aot --aot-cache data/work/c.maot", "a.mapp") });
    assert_eq!(of("a.mapp", "--store one --tui"), Launch { store: true, ..plain("run a.mapp --store one --tui", "a.mapp") });
    // What is wrong with a line `mindvm` says; it goes there as typed.
    assert_eq!(of("a.mapp", "--dir docs").args, "run a.mapp --dir docs");
    assert_eq!(of("a.mapp", "--dir docs=").args, "run a.mapp --dir docs=");
    assert_eq!(of("a.mapp", "--dir docs=:rw").args, "run a.mapp --dir docs=:rw");
    assert_eq!(of("a.mapp", "--dir").args, "run a.mapp --dir");
    assert_eq!(of("a.mapp", "--store").args, "run a.mapp --store");
    assert_eq!(of("a.mapp", "").lent(), "RUNS IN MINDVM WITH ITS OWN DIRECTORY TO READ, NO BLOCK STORE AND NO NETWORK");
    assert_eq!(of("a.mapp", "--store s --dir d=d").lent(), "RUNS IN MINDVM WITH THE USER'S FILES FOR WHAT THE LINE NAMES, THE BLOCK STORE AND NO NETWORK");
    // What fm may ask for: a package by its file, drawn as text or not.
    for args in ["/a.mapp", "ram:a.mapp --tui", " a.mapp  --tui "] { assert!(from_program(args), "{}", args); }
    for args in ["", "a", "-a.mapp", "a.mapp --tui x", "a.mapp x", "a.mapp --dir d=data:rw", "mindvm a.mapp"] { assert!(!from_program(args), "{:?}", args); }
}

#[test]
fn the_links_client_gets_at_once_what_a_program_is_asked_but_not_the_policy() {
    // 800-APP-0102, for 800-LNK-0015: no one is at the shell's window for the link's client in developer mode. What reads
    // and, by the maintainer's choice (a) of 2026-10-22, what changes the machine run at once.
    use clients::{taken_by, Client, Taken};
    let link = |line: &str| taken_by(line, Client::Link);
    for line in ["ps", "ip", "net", "netgrants", "date", "netpolicy", "help kill", "netstat -i", "ping -c 1 10.0.2.2", "nslookup ya.ru", "logs 7", "stat caps 7",
                 "pmap 7", "caps 3", "kill 7", "stop", "reboot", "reboot -f", "poweroff", "shutdown -f", "budget 7 5 10", "date set 2026-10-22 12:00", "logger hello",
                 "tpm", "fetch ya.ru /", "https ya.ru", "ps > data/ps.txt", "logs 7 >> ram:logs.txt"] { assert_eq!(link(line), Taken::Now, "{}", line); }
    // Never over the link: a change of the network policy (800-NET-0038), the machine's modes, scripts, the screen's own
    // commands, programs and statements.
    for line in ["netpolicy add allow x", "netpolicy remove allow x", "netrevoke fetch", "mode", "mode maintenance", "msh /diag/quick.msh", "msh -c \"print(1)\"",
                 "fg 1", "keymap ru", "screenshot", "voice on", "run fm", "fm", "caps", "let x = 1", "clear", "", "date 1", "date zone +03:00", "netrevoke fetch > ram:x",
                 "ls > ram:x"] { assert_eq!(link(line), Taken::Refused, "{:?}", line); }
    // A program's client is still asked for the same lines.
    for line in ["kill 7", "reboot", "netpolicy add allow x", "ps > data/ps.txt"] { assert_eq!(taken_by(line, Client::Program), Taken::Asked, "{}", line); }
}

#[test]
fn the_links_console_gets_scripts_and_the_policy_but_never_mode() {
    // 800-APP-0108, for 800-LNK-0019: in the owner's `link-console` mode the link's line is the console's after a yes.
    use clients::{taken_by, Client, Taken};
    let console = |line: &str| taken_by(line, Client::LinkConsole);
    for line in ["msh /data/link/effector/start.msh", "msh diag.msh", "netpolicy add allow x", "netpolicy remove allow x", "netrevoke fetch", "netrevoke fetch > ram:x",
                 "msh /diag/quick.msh > ram:out.txt"] { assert_eq!(console(line), Taken::Now, "{}", line); }
    // Never, in this mode too: the machine's modes, code typed for `msh -c`, options, two files.
    for line in ["mode", "mode maintenance on", "mode development off", "msh -c \"print(1)\"", "msh --check a.msh", "msh", "msh a.msh b.msh", "mode > ram:x"] {
        assert_eq!(console(line), Taken::Refused, "{:?}", line);
    }
    // Every other line as for the link's client, and without the mode the rule is unchanged.
    for line in ["ps", "kill 7", "reboot", "date set 2026-10-22 12:00", "ps > data/ps.txt", "fg 1", "keymap ru", "run fm", "fm", "let x = 1", "clear", "", "caps", "help kill"] {
        assert_eq!(console(line), taken_by(line, Client::Link), "{:?}", line);
    }
    for line in ["msh /data/link/effector/start.msh", "netpolicy add allow x", "netrevoke fetch"] { assert_eq!(taken_by(line, Client::Link), Taken::Refused, "{}", line); }
}

#[test]
fn the_links_console_switches_remote_update_only_with_the_owners_leave() {
    // 801-APP-0139 (EFF's request of 2026-10-29): `mode remote-update on|off` is the one `mode` the link's console sends;
    // the shell then runs it only while init reports `link-remote-update`.
    use clients::{taken_by, Client, Taken};
    use modes::{link_may, parse};
    for line in ["mode remote-update on", "mode REMOTE-UPDATE off", "mode remote-update on the server's release 202611141200"] {
        assert_eq!(taken_by(line, Client::LinkConsole), Taken::Now, "{}", line);
        assert!(link_may(&parse(line.trim_start_matches("mode ")).unwrap(), true), "{}", line);
        assert!(!link_may(&parse(line.trim_start_matches("mode ")).unwrap(), false), "{}: not without link-remote-update", line);
    }
    // Never the link's leave itself, the modes, or `mode` from the link's client, an SSH session or a lent program.
    for line in ["mode link-remote-update on", "mode link-remote-update off", "mode development on", "mode maintenance off", "mode", "mode remote-update", "mode remote-update up"] {
        assert_eq!(taken_by(line, Client::LinkConsole), Taken::Refused, "{:?}", line);
    }
    for client in [Client::Link, Client::Remote, Client::Program] {
        assert_eq!(taken_by("mode remote-update on", client), Taken::Refused, "{:?}", client);
    }
    for args in ["link-remote-update on", "development on", "maintenance off"] { assert!(!link_may(&parse(args).unwrap(), true), "{}", args); }
}

#[test]
fn an_ssh_sessions_line_runs_at_once_as_the_links_but_writes_no_file() {
    // 112-APP-0136, for 112-NET-0072: a login's console is never asked on the machine's screen.
    use clients::{taken_by, Client, Taken};
    let remote = |line: &str| taken_by(line, Client::Remote);
    for line in ["ps", "ip", "netgrants", "date", "netpolicy", "help kill", "netstat -i", "ping -c 1 10.0.2.2", "logs 7", "stat caps 7", "pmap 7", "caps 3", "kill 7",
                 "reboot", "poweroff", "shutdown -f", "budget 7 5 10", "date set 2026-11-12 12:00", "logger hello", "hostname dexp", "fetch ya.ru /", "volume"] {
        assert_eq!(remote(line), Taken::Now, "{}", line);
        assert_eq!(taken_by(line, Client::Link), Taken::Now, "{}", line);
    }
    // Refused as for the link: the policy's changes, modes, scripts, the screen's commands, programs, the firmware's and
    // the updater's commands.
    for line in ["netpolicy add allow x", "netrevoke fetch", "mode", "mode maintenance on", "msh /diag/quick.msh", "msh -c \"print(1)\"", "fg 1", "keymap ru",
                 "screenshot", "voice on", "run fm", "fm", "caps", "let x = 1", "clear", "", "boot", "update apply", "passphrase set", "ls", "cat data/x"] {
        assert_eq!(remote(line), Taken::Refused, "{:?}", line);
    }
    // Refused besides: a file written in the shell's name, the files being the key's `files` right's, and the TPM.
    for line in ["ps > data/ps.txt", "logs 7 >> ram:logs.txt", "tpm", "tpm seal x"] {
        assert_eq!(remote(line), Taken::Refused, "{:?}", line);
        assert_ne!(taken_by(line, Client::Link), Taken::Refused, "{:?}", line);
    }
    // Nothing a remote line gets is asked.
    for line in ["kill 7", "reboot", "hostname dexp", "date set 2026-11-12 12:00", "logs 7"] { assert_ne!(remote(line), Taken::Asked, "{}", line); }
}

#[test]
fn run_d_names_a_memory_domain_before_the_program() {
    // 312-APP-0134: `run -d <domain> <program> [arguments] [&]`.
    use domainrun::split;
    assert_eq!(split("blocks names"), Ok(None));
    assert_eq!(split("-d 3 blocks names m/"), Ok(Some((3, "blocks names m/"))));
    assert_eq!(split("  -d   0   blocks"), Ok(Some((0, "blocks"))));
    assert_eq!(split("-d 65535 data/apps/agent/agent.elf -v"), Ok(Some((65535, "data/apps/agent/agent.elf -v"))));
    // A word that starts with -d is no option; a program's own -d after its name is its argument.
    assert_eq!(split("-dx blocks"), Ok(None));
    assert_eq!(split("blocks -d 3 names"), Ok(None));
    // No number, one too big or not one, or no program.
    for words in ["-d", "-d blocks", "-d 65536 blocks", "-d -1 blocks", "-d 3", "-d 3   ", "-d x3 blocks"] { assert_eq!(split(words), Err(()), "{:?}", words); }
    // Each refusal has its text, and no other code has one.
    for code in [domainrun::NOT_ASKED, domainrun::NOT_LENT, domainrun::NOT_FOUND, domainrun::NOT_OURS, domainrun::FULL, domainrun::NO_CLIENT, domainrun::SERVICE] {
        assert!(domainrun::text(code).is_some_and(|t| t.starts_with("RUN -D")), "{}", code);
    }
    assert_eq!(domainrun::text(usize::MAX - 9), None);
}

#[test]
fn a_line_splits_at_its_redirection() {
    // 000-APP-0074: `>` and `>>` after a command, one file at the end; `>` inside double quotes is text.
    use redirect::{split, Split};
    assert_eq!(split("ls data > ram:l.txt"), Ok(Some(Split { command: "ls data", append: false, file: "ram:l.txt" })));
    assert_eq!(split("dmesg -s battery >>data/battery.txt"), Ok(Some(Split { command: "dmesg -s battery", append: true, file: "data/battery.txt" })));
    assert_eq!(split("ls>x"), Ok(Some(Split { command: "ls", append: false, file: "x" })));
    assert_eq!(split("ls data"), Ok(None));
    assert_eq!(split(r#"msh -c "print(2 > 1)""#), Ok(None));
    assert_eq!(split(r#"msh -c "print(2 > 1)" > ram:out.txt"#), Ok(Some(Split { command: r#"msh -c "print(2 > 1)""#, append: false, file: "ram:out.txt" })));
    assert!(split("> ram:x").is_err(), "no command");
    assert!(split("ls >").is_err(), "no file");
    assert!(split("ls > a b").is_err(), "two words after >");
    assert!(split("ls > a > b").is_err(), "two redirections");
    assert!(split("ls >>> a").is_err());
    assert!(split("run app & > ram:x").is_err(), "a background command");
    assert!(split("run app > ram:x &").is_err(), "& after the file");
}

#[test]
fn output_lines_go_to_the_file_and_errors_to_the_screen() {
    use redirect::{Lines, LONG};
    let (mut lines, mut file, mut shown) = (Lines::default(), Vec::new(), Vec::new());
    // A line comes whole even when its bytes come in pieces; one that starts `ERROR: ` is shown.
    lines.feed(b"one\ntw", &mut file, &mut shown);
    assert_eq!((file.as_slice(), shown.as_slice()), (&b"one\n"[..], &b""[..]));
    lines.feed(b"o\nERROR: CAT: NOT FOUND\nthree", &mut file, &mut shown);
    assert_eq!((file.as_slice(), shown.as_slice()), (&b"one\ntwo\n"[..], &b"ERROR: CAT: NOT FOUND\n"[..]));
    lines.finish(&mut file, &mut shown);
    assert_eq!(file.as_slice(), &b"one\ntwo\nthree"[..], "the last line without its end");
    // A long line without an end goes into the file in pieces.
    let (mut lines, mut file, mut shown) = (Lines::default(), Vec::new(), Vec::new());
    lines.feed(&vec![b'x'; LONG + 10], &mut file, &mut shown);
    assert_eq!(file.len(), LONG);
    lines.finish(&mut file, &mut shown);
    assert_eq!((file.len(), shown.len()), (LONG + 10, 0));
}

#[test]
fn a_client_is_asked_before_its_output_goes_into_a_file() {
    // 000-APP-0074: `>` writes a file in the shell's name, so a command taken at once is asked; a refused one stays so.
    use clients::{taken_by, Client, Taken};
    let taken = |line: &str| taken_by(line, Client::Program);
    assert_eq!(taken("ps"), Taken::Now);
    assert_eq!(taken("ps > data/ps.txt"), Taken::Asked);
    assert_eq!(taken("logs 7 >> ram:logs.txt"), Taken::Asked);
    assert_eq!(taken("ls > ram:x"), Taken::Refused, "ls is console's own");
    assert_eq!(taken("ps > a b"), Taken::Refused, "a line that is wrong");
}

#[test]
fn the_first_frame_and_a_slow_step_before_it_are_logged_once() {
    let mut start = start::Start::new(1_000);
    assert_eq!(start.step("THE FOCUS (THE KERNEL)", 1_200), None);
    assert_eq!(start.step("THE BOOT'S LOG (LOGD)", 1_200 + start::SLOW_MS), None, "exactly 5 s is not slow");
    assert_eq!(start.step("THE SERIAL LINE", 7_300), None, "1.1 s since the last step");
    let mut start = start::Start::new(500);
    assert_eq!(start.step("THE BOOT'S LOG (LOGD)", 6_501).as_deref(), Some("[SHELL] THE BOOT'S LOG (LOGD) TOOK 6001 MS BEFORE THE FIRST FRAME"));
    assert_eq!(start.step("THE SERIAL LINE", 7_000), None, "each step is timed from the last one");
    assert!(!start.drawn());
    assert_eq!(start.frame(2560, 1440, 7_949).as_deref(), Some("[SHELL] FIRST FRAME 2560X1440 AT 7.9 S"));
    assert!(start.drawn());
    assert_eq!(start.frame(2560, 1440, 8_000), None, "one line for the first frame");
    assert_eq!(start.step("THE SERIAL LINE", 60_000), None, "nothing after the first frame");
    let mut start = start::Start::new(0);
    start.stop();
    assert_eq!(start.step("THE SERIAL LINE", 60_000), None, "nothing is timed without a screen");
    assert_eq!(start.frame(640, 480, 60_000), None);
}

#[test]
fn wm_starts_at_boot_where_data_wm_conf_says_desktop_on() {
    use desktop::{read, step, Seen, Step};
    // `desktop` in wm's syntax: off without it, the last one counts, a comment and other keys left alone.
    assert_eq!(read(""), (false, None));
    assert_eq!(read("background = aquarium\ndesk = auto\n"), (false, None), "desk is not desktop");
    assert_eq!(read("# desktop = on\ndesktop = on\n"), (true, None));
    assert_eq!(read("scale = auto; desktop = on # at each boot"), (true, None));
    assert_eq!(read("desktop = on\ndesktop = off\n"), (false, None));
    assert_eq!(read("  desktop=on  "), (true, None));
    assert_eq!(read("desktop = on\ndesktop = yes\n"), (true, Some(String::from("line 2: desktop is on or off"))), "the one before kept");
    assert_eq!(read("desktop = ON"), (false, Some(String::from("line 1: desktop is on or off"))));
    // When: at once at a free first console; a second later while it is busy, not at all after the minute; never in a
    // safe start, without a screen, or beside a wm running.
    let seen = |safe, screen, running, free, last| Seen { safe, screen, running, free, last };
    assert_eq!(step(&seen(false, true, None, true, false)), Step::Start);
    assert_eq!(step(&seen(false, true, None, true, true)), Step::Start);
    assert_eq!(step(&seen(false, true, None, false, false)), Step::Later);
    let not = |s: Step, what: &str| matches!(&s, Step::Not(why) if why.contains(what)) || panic!("{:?}", s);
    not(step(&seen(false, true, None, false, true)), "THE FIRST CONSOLE WAS BUSY FOR A MINUTE");
    not(step(&seen(true, true, None, true, false)), "A SAFE START");
    not(step(&seen(false, false, None, true, false)), "NO SCREEN");
    not(step(&seen(false, true, Some(7), true, false)), "WM (PID 7) RUNS ALREADY");
}

#[test]
fn a_safe_start_is_told_with_what_it_left_out() {
    let mut safe = safe::Safe::default();
    for line in ["[INIT] STARTED logd PID=2",
                 "[INIT] SAFE START: THE LAST RUN DID NOT END AS ASKED (A FREEZE, A RESET OR A CUT POWER); NOT STARTED: bcm_wifi, video_gw, audio_gw, tts, rtw89_wifi",
                 "[INIT] audio_gw LEFT OUT BY THE SAFE START, PREPARED: `svc start audio_gw` STARTS IT",
                 "[INIT] tts LEFT OUT BY THE SAFE START, PREPARED: `svc start tts` STARTS IT",
                 "[INIT] bcm_wifi NOT STARTED: NO DEVICE",
                 "[INIT] video_gw LEFT OUT BY THE SAFE START, NOT PREPARED: NoMemory",
                 "[INIT] tts LEFT OUT BY THE SAFE START, PREPARED: `svc start tts` STARTS IT"] {
        safe.line(line);
    }
    assert_eq!(safe.left_out, ["audio_gw", "tts"]);
    assert_eq!(safe.notice().unwrap(), "SAFE START: THE LAST RUN DID NOT END AS ASKED. LEFT OUT: audio_gw, tts (svc start audio_gw, svc start tts)");
    assert!(safe.notice().unwrap().len() <= 240);
}

#[test]
fn a_normal_boot_tells_nothing() {
    let mut safe = safe::Safe::default();
    // Only init's line counts: the shell's own copy of the notice in the log starts none.
    for line in ["[INIT] STARTED tts PID=21", "[SHELL] SAFE START: THE LAST RUN DID NOT END AS ASKED", "[INIT] READY"] { safe.line(line); }
    assert_eq!(safe.notice(), None);
}

#[test]
fn netstat_rows_line_up_under_the_header() {
    let row = netstat::Row { protocol: "TCP", local_port: 49153, remote: Some((0x0A00_0202, 8080)), state: netstat::state(5), sent: 120, received: 53_400, program: "download", pid: 23 };
    let line = netstat::line(&row);
    assert_eq!(line, "TCP   49153 10.0.2.2:8080         ESTABLISHED  120        53400      download (PID 23)");
    for word in ["LOCAL", "REMOTE", "STATE", "SENT", "RECEIVED", "PROGRAM"] {
        let at = netstat::HEADER.find(word).unwrap();
        assert_ne!(line.as_bytes()[at], b' ', "{} starts a column", word);
        assert_eq!(line.as_bytes()[at - 1], b' ', "{} has a space before it", word);
    }
    let udp = netstat::Row { protocol: "UDP", local_port: 68, remote: Some((0, 0)), state: netstat::state(0), sent: 0, received: 0, program: "netstack", pid: 9 };
    assert_eq!(netstat::line(&udp), "UDP   68    -                     -            0          0          netstack (PID 9)");
    assert_eq!((netstat::state(11), netstat::state(12)), ("TIME-WAIT", "?"));
}

#[test]
fn ping_takes_its_count_interval_wait_and_fast_mode() {
    let plain = ping::parse("10.0.2.2").unwrap();
    assert_eq!(plain, ping::Asked { host: "10.0.2.2", count: 3, interval_ms: 1000, wait_ms: 1000, fast: false, size: None, pattern: [0; 16], pattern_len: 0 });
    let asked = ping::parse("-c 5 -i 0.2 -w 1.5 ya.ru").unwrap();
    assert_eq!((asked.host, asked.count, asked.interval_ms, asked.wait_ms), ("ya.ru", 5, 200, 1500));
    assert_eq!(ping::parse("10.0.2.2 -C 0 -I .05").map(|a| (a.count, a.interval_ms)), Ok((0, 50)));
    // -f: the next request at once and 100 of them, unless -c or -i says otherwise.
    assert_eq!(ping::parse("-f 10.0.2.2").map(|a| (a.count, a.interval_ms, a.fast)), Ok((100, 0, true)));
    assert_eq!(ping::parse("-f -c 20 -i 0.01 10.0.2.2").map(|a| (a.count, a.interval_ms)), Ok((20, 10)));
    for wrong in ["", "-c", "-c x 10.0.2.2", "-c 1000001 h", "-i 61 h", "-i 0.0001 h", "-i 1.2.3 h", "-i . h", "-w 0.05 h", "-w 31 h",
                  "-x h", "a b"] {
        assert!(ping::parse(wrong).is_err(), "{:?}", wrong);
    }
    // -s and -p (socket.wit 2.6 ping-with): 0 to 1472 data bytes, 1 to 16 pattern bytes in pairs of hex digits.
    let sized = ping::parse("-f -c 1000 -s 1472 -p a55a0f 10.0.2.2").unwrap();
    assert_eq!((sized.size, sized.pattern(), sized.sized(), sized.fast), (Some(1472), &[0xa5, 0x5a, 0x0f][..], true, true));
    assert_eq!(ping::parse("-s 0 h").map(|a| (a.size, a.pattern_len)), Ok((Some(0), 0)));
    assert_eq!(ping::parse("-p 0xFF h").map(|a| (a.size, a.pattern().to_vec())), Ok((Some(56), vec![0xff])), "-p alone: 56 bytes");
    assert_eq!(ping::parse("-P 00112233445566778899aabbccddeeff h").map(|a| a.pattern_len), Ok(16));
    for wrong in ["-s 1473 h", "-s -1 h", "-s h", "-p abc h", "-p zz h", "-p 00112233445566778899aabbccddeeff00 h", "-p h", "-p 0x h"] {
        assert!(ping::parse(wrong).is_err(), "{:?}", wrong);
    }
    assert!(ping::parse("-s 1473 h").unwrap_err().contains("1472"));
    assert!(!ping::parse("h").unwrap().sized());
}

#[test]
fn each_request_says_its_place_in_the_run() {
    let place = |n, count| { let mut out = String::new(); ping::place(&mut out, n, count); out };
    assert_eq!((place(1, 3), place(3, 3), place(12, 100)), ("[1/3] ".to_string(), "[3/3] ".to_string(), "[12/100] ".to_string()));
    // -c 0 runs until Esc: no end to name.
    assert_eq!(place(5, 0), "[5] ");
}

#[test]
fn ping_ends_with_its_tally() {
    let line = |tally: &ping::Tally, stopped| { let mut out = String::new(); tally.line(&mut out, stopped); out };
    let mut tally = ping::Tally::default();
    assert_eq!(line(&tally, false), "PING: 0 SENT, 0 RECEIVED, 0% LOST\n");
    for us in [800, 120, 100] { tally.reply(us); }
    // The suites read `PING: 3 SENT, 3 RECEIVED` at its start.
    assert_eq!(line(&tally, false), "PING: 3 SENT, 3 RECEIVED, 0% LOST, TIME 100/340/800 US (LEAST/MEAN/MOST)\n");
    tally.lost();
    assert_eq!(line(&tally, true), "PING: 4 SENT, 3 RECEIVED, 25% LOST, TIME 100/340/800 US (LEAST/MEAN/MOST), STOPPED\n");
    let mut lost = ping::Tally::default();
    for _ in 0..3 { lost.lost(); }
    assert_eq!(line(&lost, false), "PING: 3 SENT, 0 RECEIVED, 100% LOST\n");
    // A reply whose data are not what was sent (-s, -p) is received, and named apart.
    tally.bad_data();
    assert_eq!(line(&tally, false), "PING: 4 SENT, 3 RECEIVED, 25% LOST, TIME 100/340/800 US (LEAST/MEAN/MOST), 1 WITH BAD DATA\n");
}

#[test]
fn mode_shows_the_modes_and_turns_one_on_or_off() {
    // 750-EFF-0013: `mode`, `mode development|maintenance on|off [reason]`.
    use modes::{parse, Asked, Which};
    assert_eq!(parse(""), Ok(Asked::Show));
    assert_eq!(parse("maintenance on the Mac's Wi-Fi tests"), Ok(Asked::Set { which: Which::Maintenance, on: true, reason: "the Mac's Wi-Fi tests" }));
    assert_eq!(parse("DEVELOPMENT  OFF"), Ok(Asked::Set { which: Which::Development, on: false, reason: "" }));
    for wrong in ["turbo on", "maintenance", "maintenance up", "on maintenance"] { assert_eq!(parse(wrong), Err(modes::USAGE), "{:?}", wrong); }
    assert!(parse(&format!("maintenance on {}", "x".repeat(121))).unwrap_err().contains("120"));
    let line = |d, m, by, reason| { let mut out = String::new(); modes::line(&mut out, d, m, by, reason); out };
    assert_eq!(line(false, false, "disk", ""), "MODE: NORMAL (NO EFFECTOR SERVICES), SET BY disk\n");
    assert_eq!(line(false, true, "operator", "tests"), "MODE: MAINTENANCE, SET BY operator: tests\n");
    assert_eq!(line(true, true, "mind", ""), "MODE: DEVELOPMENT AND MAINTENANCE, SET BY mind\n");
    // The question names the mode and what the agent may do; the normal mode puts nothing above the prompt.
    let mut asked = String::new();
    modes::question(&mut asked, Which::Maintenance);
    assert!(asked.starts_with("TURN THE MAINTENANCE MODE ON?") && asked.contains("DATA/EFFECTOR/POLICY") && asked.contains("MODE MAINTENANCE OFF"), "{}", asked);
    let mut notice = String::new();
    assert!(!modes::notice(&mut notice, false, false, "disk") && notice.is_empty());
    assert!(modes::notice(&mut notice, true, false, "disk") && notice.starts_with("THE DEVELOPMENT MODE IS ON (SET BY disk)"), "{}", notice);
}

#[test]
fn mode_switches_the_owners_remote_update_permissions() {
    // 801-APP-0139: `mode remote-update|link-remote-update on|off [reason]` (init.wit 1.11, 751-KRN-0185).
    use modes::{parse, Asked, Which};
    assert_eq!(parse("remote-update on bench release"), Ok(Asked::Set { which: Which::RemoteUpdate, on: true, reason: "bench release" }));
    assert_eq!(parse("Link-Remote-Update OFF"), Ok(Asked::Set { which: Which::LinkRemoteUpdate, on: false, reason: "" }));
    for wrong in ["remote on", "remote-update", "remote-updates on", "link-remote-update maybe"] { assert_eq!(parse(wrong), Err(modes::USAGE), "{:?}", wrong); }
    assert!(modes::USAGE.contains("REMOTE-UPDATE|LINK-REMOTE-UPDATE"));
    assert_eq!((modes::name(Which::RemoteUpdate), modes::name(Which::LinkRemoteUpdate)), ("REMOTE-UPDATE", "LINK-REMOTE-UPDATE"));
    // The state line, whether each counts now.
    let permissions = |r, l| { let mut out = String::new(); modes::permissions(&mut out, r, l); out };
    assert_eq!(permissions(false, false), "REMOTE UPDATE: OFF; THE LINK'S CONSOLE MAY SWITCH IT: NO\n");
    assert_eq!(permissions(true, true), "REMOTE UPDATE: ON (A RELEASE SENT THROUGH THE EFFECTOR SERVER MAY BE INSTALLED); THE LINK'S CONSOLE MAY SWITCH IT: YES\n");
    // The questions say what each allows and that it lasts.
    let question = |which| { let mut out = String::new(); modes::question(&mut out, which); out };
    let remote = question(Which::RemoteUpdate);
    assert!(remote.starts_with("TURN REMOTE-UPDATE ON?") && remote.contains("EFFECTOR SERVER MAY THEN BE INSTALLED") && remote.contains("MODE REMOTE-UPDATE OFF"), "{}", remote);
    let link = question(Which::LinkRemoteUpdate);
    assert!(link.starts_with("TURN LINK-REMOTE-UPDATE ON?") && link.contains("THE LINK'S CONSOLE (THE CABLE) MAY THEN TURN REMOTE-UPDATE ON OR OFF"), "{}", link);
    // The notice while remote-update counts, with the test keys named; nothing while it does not.
    let notice = |r, l, t| { let mut out = String::new(); (modes::remote_notice(&mut out, r, l, t), out) };
    assert_eq!(notice(false, true, true), (false, String::new()));
    let (shown, text) = notice(true, false, false);
    assert!(shown && text == "REMOTE UPDATE ON: A RELEASE SENT THROUGH THE EFFECTOR SERVER MAY BE INSTALLED; THE LINK'S CONSOLE MAY NOT SWITCH IT. MODE REMOTE-UPDATE OFF ENDS IT.\n", "{}", text);
    let (_, text) = notice(true, true, true);
    assert!(text.contains("(THE TEST KEYS: ANY RELEASE FROM THE SERVER IS ACCEPTED)") && text.contains("THE LINK'S CONSOLE MAY SWITCH IT"), "{}", text);
}

#[test]
fn fg_takes_a_programs_name_and_lists_several() {
    // The maintainer's request of 2026-10-22: fg <name>; the PIDs when several answer.
    let tasks = [(1, "clock"), (2, "clock"), (3, "app"), (4, "app2"), (5, "wm"), (6, "dzen-clock")];
    let found = |text| pick::matching(text, tasks.iter().copied()).collect::<Vec<_>>();
    assert_eq!(found("wm"), vec![(5, "wm")]);
    assert_eq!(found("WM"), vec![(5, "wm")], "any case");
    // A name some are called keeps to them; else those whose name holds the text.
    assert_eq!(found("clock"), vec![(1, "clock"), (2, "clock")]);
    assert_eq!(found("app"), vec![(3, "app")]);
    assert_eq!(found("dzen"), vec![(6, "dzen-clock")]);
    assert_eq!(found("lock"), vec![(1, "clock"), (2, "clock"), (6, "dzen-clock")]);
    assert_eq!(found("nosuch"), vec![]);
    let picked = |text| pick::picked(pick::matching(text, tasks.iter().copied()));
    assert_eq!((picked("wm"), picked("clock"), picked("nosuch")), (pick::Picked::One(5), pick::Picked::Several, pick::Picked::None));
}

#[test]
fn a_pipe_splits_a_line_between_the_command_and_the_program() {
    // 000-APP-0074: `command | program`, the command's output the program's text input.
    assert_eq!(pipe::split("ps | grep wm"), Ok(Some(pipe::Split { writer: "ps", reader: "grep wm" })));
    assert_eq!(pipe::split("ps"), Ok(None));
    assert_eq!(pipe::split("write ram:x \"a | b\""), Ok(None), "a | inside quotes is text");
    for wrong in ["| grep x", "ps |", "ps || grep x", "ps | grep x &", "run clock & | grep x", "ps | grep a |", "ps | grep a || grep b",
                  "ps | grep a | grep b &", "ps | grep a < ram:x"] {
        assert!(pipe::split(wrong).is_err(), "{:?}", wrong);
    }
    // Several pipes: each program reads what the one before it prints; the whole line is checked before it runs.
    let split = pipe::split("dmesg | grep SHELL | grep -c START").unwrap().unwrap();
    assert_eq!(split, pipe::Split { writer: "dmesg", reader: "grep SHELL | grep -c START" });
    assert_eq!(pipe::readers(split).collect::<Vec<_>>(), ["grep SHELL", "grep -c START"]);
    assert_eq!(pipe::readers(pipe::split("ps | grep wm").unwrap().unwrap()).collect::<Vec<_>>(), ["grep wm"]);
    assert_eq!(pipe::readers(pipe::split("a | b | \"c | d\" | e").unwrap().unwrap()).collect::<Vec<_>>(), ["b", "\"c | d\"", "e"]);
    assert!(pipe::split("ps | grep a | | grep b").unwrap_err().contains("||"));
    assert!(pipe::split("ps | grep a < ram:x").unwrap_err().starts_with("< GIVES THE FIRST COMMAND"));
    // `<` before the first `|` is that command's.
    assert_eq!(pipe::split("grep a < ram:x | grep b"), Ok(Some(pipe::Split { writer: "grep a < ram:x", reader: "grep b" })));
}

#[test]
fn an_input_splits_a_line_between_the_program_and_its_file() {
    // 000-APP-0074: `program < file`, the file the program's text input.
    assert_eq!(redirect::input("grep wm < ram:ps.txt"), Ok(Some(redirect::Input { command: "grep wm", file: "ram:ps.txt" })));
    assert_eq!(redirect::input("sha256 <notes.txt"), Ok(Some(redirect::Input { command: "sha256", file: "notes.txt" })));
    assert_eq!(redirect::input("grep wm"), Ok(None));
    assert_eq!(redirect::input("write ram:x \"a < b\""), Ok(None), "a < inside quotes is text");
    assert!(redirect::input("< ram:x").unwrap_err().starts_with("A PROGRAM COMES BEFORE <"));
    assert!(redirect::input("grep a <").unwrap_err().starts_with("A FILE COMES AFTER <"));
    for wrong in ["grep a < x y", "grep a < x < y", "grep a < \"x\"", "grep a & < x"] {
        assert!(redirect::input(wrong).is_err(), "{:?}", wrong);
    }
    assert!(redirect::input("grep a & < x").unwrap_err().contains("&"));
}

#[test]
fn update_takes_its_requests_and_says_what_the_updater_holds() {
    // 351-APP-0029: the updater's view, its channel (update.wit 1.1 `metadata`, 351-UPD-0025) and the questions.
    use updates::{parse, Asked, View, USAGE};
    assert_eq!(parse(""), Ok(Asked::Status));
    assert_eq!(parse("status"), Ok(Asked::Status));
    assert_eq!(parse("CHECK"), Ok(Asked::Check));
    assert_eq!(parse("fetch"), Ok(Asked::Fetch(None)));
    assert_eq!(parse("fetch 6"), Ok(Asked::Fetch(Some(6))));
    assert_eq!(parse("plan"), Ok(Asked::Plan));
    assert_eq!(parse("Install"), Ok(Asked::Install));
    assert_eq!(parse("apply"), Ok(Asked::Apply(3)));
    assert_eq!(parse("apply 1"), Ok(Asked::Apply(1)));
    assert_eq!(parse("apply 9"), Ok(Asked::Apply(9)));
    assert_eq!(parse("rollback"), Ok(Asked::Rollback));
    assert_eq!(parse("kept"), Ok(Asked::Kept));
    for line in ["apply 0", "apply 10", "apply x", "apply 3 4", "status now", "install 6", "rollback a", "kept 6", "fetch 0", "fetch x", "fetch 6 7", "plan 6"] { assert_eq!(parse(line), Err(USAGE), "{}", line); }
    // 351-APP-0132: the releases the block store keeps (update.wit 1.5 `kept`), newest first, their bytes grouped by
    // thousands; a release whose blobs were not read, and none kept.
    let mut kept = String::new();
    updates::kept(&mut kept, &[updates::Kept { version: 6, pin: 2, root: "bafkreia", bytes: 26_677_432 },
                               updates::Kept { version: 5, pin: 1, root: "NOT A CID", bytes: 0 },
                               updates::Kept { version: 0, pin: 3, root: "bafkreib", bytes: 1_000_000_007 }]);
    assert_eq!(kept, "UPDATE: KEPT VERSION 6, PIN 2, 26 677 432 BYTES, ROOT bafkreia\n\
                      UPDATE: KEPT VERSION 5, PIN 1, ITS BYTES NOT READ, ROOT NOT A CID\n\
                      UPDATE: KEPT VERSION NOT KNOWN, PIN 3, 1 000 000 007 BYTES, ROOT bafkreib\n");
    kept.clear();
    updates::kept(&mut kept, &[updates::Kept { version: 7, pin: 4, root: "r", bytes: 999 }]);
    assert_eq!(kept, "UPDATE: KEPT VERSION 7, PIN 4, 999 BYTES, ROOT r\n");
    kept.clear();
    updates::kept(&mut kept, &[]);
    assert_eq!(kept, "UPDATE: NO RELEASE KEPT IN THE BLOCK STORE\n");
    let mut out = String::new();
    let trial = View { slot: b'B', trial: true, running: 6, recorded: b'B', confirmed: false, staged: 0, failure: "" };
    updates::state(&mut out, &trial);
    assert_eq!(out, "UPDATE: RUNNING SLOT B ON TRIAL, VERSION 6\nUPDATE: THE NEWER BOOT RECORD NAMES SLOT B, NOT CONFIRMED\nUPDATE: NOTHING STAGED IN THE OTHER SLOT\n");
    out.clear();
    // Booted on trial and confirmed since: the trial is over, as the updater stages again (the updater suite's view).
    updates::state(&mut out, &View { confirmed: true, ..trial });
    assert_eq!(out, "UPDATE: RUNNING SLOT B, VERSION 6\nUPDATE: THE NEWER BOOT RECORD NAMES SLOT B, CONFIRMED\nUPDATE: NOTHING STAGED IN THE OTHER SLOT\n");
    out.clear();
    let staged = View { slot: b'A', trial: false, running: 5, recorded: b'A', confirmed: true, staged: 6, failure: "expired" };
    updates::state(&mut out, &staged);
    assert_eq!(out, "UPDATE: RUNNING SLOT A, VERSION 5\nUPDATE: THE NEWER BOOT RECORD NAMES SLOT A, CONFIRMED\nUPDATE: STAGED IN SLOT B: VERSION 6\nUPDATE: THE LAST FAILURE: expired\n");
    out.clear();
    let root = View { slot: 0, trial: false, running: 0, recorded: 0, confirmed: false, staged: 0, failure: "" };
    updates::state(&mut out, &root);
    assert!(out.starts_with("UPDATE: RUNNING FROM THE VOLUME'S ROOT, NOT A SLOT, VERSION NOT KNOWN\nUPDATE: NO BOOT RECORD NAMES A SLOT\n"), "{}", out);
    out.clear();
    updates::channel(&mut out, "stable", 6, 5, "2026-12-01T00:00:00Z", false, true);
    assert_eq!(out, "UPDATE: CHANNEL stable: VERSION 6, MINIMUM 5, EXPIRES 2026-12-01T00:00:00Z, READ FROM THE SOURCE\n");
    out.clear();
    updates::channel(&mut out, "stable", 5, 5, "2026-01-01T00:00:00Z", true, false);
    assert!(out.contains("KEPT IN THE RUNNING SLOT") && out.contains("FETCH AND APPLY WAIT FOR A CURRENT ONE, ROLLBACK STAYS POSSIBLE"), "{}", out);
    out.clear();
    updates::channel(&mut out, "", 0, 0, "", false, false);
    assert_eq!(out, "UPDATE: THE UPDATER HOLDS NO CHANNEL\n");
    out.clear();
    updates::offer(&mut out, "stable", 6, 5, "2026-12-01T00:00:00Z", 5);
    assert_eq!(out, "UPDATE: CHANNEL stable OFFERS VERSION 6 (MINIMUM 5, EXPIRES 2026-12-01T00:00:00Z); RUNNING VERSION 5\n");
    out.clear();
    updates::apply_question(&mut out, &staged, 1);
    assert_eq!(out, "APPLY VERSION 6 (RUNNING 5)? THE MACHINE RESTARTS INTO SLOT B ON TRIAL WITH 1 TRY, FALLING BACK TO SLOT A.");
    out.clear();
    updates::rollback_question(&mut out, &staged);
    assert!(out.starts_with("ROLL BACK TO SLOT B? ") && out.ends_with("FALLING BACK TO SLOT A."), "{}", out);
    // After a restart nothing reads as staged, but the other slot may hold a release: the updater checks it.
    out.clear();
    updates::apply_question(&mut out, &View { staged: 0, ..staged }, 3);
    assert_eq!(out, "APPLY THE RELEASE IN SLOT B (RUNNING 5)? THE MACHINE RESTARTS INTO SLOT B ON TRIAL WITH 3 TRIES, FALLING BACK TO SLOT A.");
    // What the updater would refuse whatever the other slot holds is answered without a question.
    assert_eq!(updates::refused(&root), Some(updates::NO_SLOT));
    assert_eq!(updates::refused(&trial), Some(updates::TRIAL));
    assert_eq!(updates::refused(&View { confirmed: true, ..trial }), None, "a trial confirmed since: the updater stages and rolls back again");
    assert_eq!(updates::refused(&View { trial: false, ..trial }), None);
    assert_eq!(updates::refused(&staged), None);
    assert_eq!(updates::error(8), "THE CHANNEL NAMES THE RUNNING VERSION OR AN OLDER ONE");
    assert_eq!(updates::error(15), "THE CHANNEL, OR THE OTHER SLOT, HOLDS ANOTHER VERSION NOW THAN THE ONE NAMED");
    assert_eq!(updates::error(99), "THE UPDATER ANSWERED AN ERROR");
}

// An updater whose channel moves as the test says, and a person whose answers are given beforehand (351-APP-0201).
#[derive(Default)]
struct Bench {
    channel: Vec<u64>, // what the channel names at each call from now on, the last one for good (0: nothing newer)
    staged: u64, layout: bool, words: u32, // it reads the store in another layout, and how many yeses of the shell it took
    down: Option<consent::Refusal>, // what `offered` says instead
    answers: Vec<bool>, said: Vec<String>, done: Vec<String>,
}

impl Bench {
    fn new(channel: &[u64], answers: &[bool]) -> Bench { Bench { channel: channel.to_vec(), answers: answers.to_vec(), ..Bench::default() } }
    fn named(&mut self) -> u64 { if self.channel.len() > 1 { self.channel.remove(0) } else { self.channel[0] } }
    fn said(&self, what: &str) -> usize { self.said.iter().filter(|line| line.contains(what)).count() }
}

impl consent::Desk for Bench {
    fn offered(&mut self) -> Result<u64, consent::Refusal> {
        if let Some(why) = self.down { return Err(why); }
        match self.named() { 0 => Err(consent::Refusal::Error(updates::OLDER)), version => Ok(version) }
    }
    fn plan(&mut self, version: u64) -> Result<consent::Release, consent::Refusal> {
        if self.named() != version { return Err(consent::Refusal::Error(updates::CHANGED)); }
        Ok(consent::Release { version, minimum: 5, expires: "2027-01-01T00:00:00Z".into(), files: 80, bytes: 65_354_651, changes_store: self.layout })
    }
    fn fetch(&mut self, version: u64) -> Result<u64, consent::Refusal> {
        if self.named() != version { return Err(consent::Refusal::Error(updates::CHANGED)); }
        self.done.push(format!("fetch {version}"));
        self.staged = version;
        Ok(version)
    }
    fn apply(&mut self, version: u64, tries: u8) -> Result<(), consent::Refusal> {
        if self.staged != version { return Err(consent::Refusal::Error(updates::CHANGED)); }
        self.words += 1;
        if self.layout && self.words < 2 { return Err(consent::Refusal::Error(updates::DENIED)); }
        self.done.push(format!("apply {version} {tries}"));
        Ok(())
    }
    fn say(&mut self, line: &str) { self.said.push(line.into()); }
    fn ask(&mut self, question: &str) -> bool {
        self.said.push(format!("? {question}"));
        assert!(!self.answers.is_empty(), "a question too many: {:?}", self.said);
        self.answers.remove(0)
    }
}

#[test]
fn an_update_takes_two_yeses_each_for_the_version_shown() {
    use consent::{both, download, show, Refusal};
    let view = updates::View { slot: b'A', trial: false, running: 5, recorded: b'A', confirmed: true, staged: 0, failure: "" };
    // Shown, fetched after the first yes, booted after the second.
    let mut desk = Bench::new(&[6], &[true, true]);
    both(&mut desk, &view, 3);
    assert_eq!(desk.done, ["fetch 6", "apply 6 3"]);
    assert_eq!(desk.said, ["VERSION 6 (RUNNING 5), MINIMUM 5, EXPIRES 2027-01-01T00:00:00Z", "80 FILES, 65 354 651 BYTES AT THE MOST: WHAT THE DISK HOLDS OF THEM ALREADY IS NOT FETCHED",
                           "? DOWNLOAD VERSION 6 INTO SLOT B? NOTHING IS INSTALLED YET.", "VERSION 6 STAGED IN THE OTHER SLOT",
                           "? APPLY VERSION 6 (RUNNING 5)? THE MACHINE RESTARTS INTO SLOT B ON TRIAL WITH 3 TRIES, FALLING BACK TO SLOT A.", "THE MACHINE RESTARTS INTO SLOT B ON TRIAL"]);
    // Not yet: nothing is fetched; and with the first yes alone nothing is applied.
    let mut desk = Bench::new(&[6], &[false]);
    both(&mut desk, &view, 3);
    assert!(desk.done.is_empty() && desk.said.last().unwrap() == "NOT DOWNLOADED", "{:?}", desk.said);
    let mut desk = Bench::new(&[6], &[true, false]);
    both(&mut desk, &view, 3);
    assert_eq!((desk.done.as_slice(), desk.said.last().unwrap().as_str()), (["fetch 6".to_string()].as_slice(), "NOT APPLIED: VERSION 6 STAYS STAGED IN SLOT B"));
    // The channel names 7 between the list and the yes to 6: nothing of either is fetched, 7 is shown and asked about.
    let mut desk = Bench::new(&[6, 6, 7], &[true, false]);
    both(&mut desk, &view, 3);
    assert!(desk.done.is_empty() && desk.said("THE CHANNEL NAMES ANOTHER VERSION NOW: NOTHING FETCHED") == 1, "{:?}", desk.said);
    assert_eq!((desk.said("? DOWNLOAD VERSION 6"), desk.said("? DOWNLOAD VERSION 7"), desk.said("? APPLY")), (1, 1, 0));
    let mut desk = Bench::new(&[6, 6, 7], &[true, true]);
    assert_eq!(download(&mut desk, &view).map(|r| r.version), Some(7));
    assert_eq!(desk.done, ["fetch 7"]);
    // It moves while it is being shown: read again without a word, but not for ever.
    let mut desk = Bench::new(&[6, 7, 7], &[]);
    assert_eq!(show(&mut desk, 5).map(|r| r.version), Some(7));
    assert_eq!(desk.said("VERSION 6"), 0);
    let mut desk = Bench::new(&[6, 7, 6, 7, 6, 7, 6], &[]);
    assert_eq!(show(&mut desk, 5), None);
    assert_eq!(desk.said, ["THE CHANNEL CHANGES WHILE IT IS READ: ASK AGAIN LATER"]);
    // Nothing newer, or no answer: said, and no question.
    let mut desk = Bench::new(&[0], &[]);
    both(&mut desk, &view, 3);
    assert_eq!(desk.said, [updates::error(updates::OLDER)]);
    let mut desk = Bench { down: Some(Refusal::Silent), ..Bench::new(&[6], &[]) };
    both(&mut desk, &view, 3);
    assert_eq!(desk.said, ["THE UPDATER DOES NOT ANSWER"]);
}

#[test]
fn an_update_staged_before_is_asked_about_once_more() {
    use consent::{both, install, Refusal};
    let view = updates::View { slot: b'A', trial: false, running: 5, recorded: b'A', confirmed: true, staged: 6, failure: "" };
    let staged = |channel: &[u64], answers: &[bool]| Bench { staged: 6, ..Bench::new(channel, answers) };
    // The slot holds what the channel names, or the source is away: the second question alone.
    for (channel, down, words) in [(6, None, 1), (0, None, 1), (6, Some(Refusal::Error(3)), 2)] {
        let mut desk = Bench { down, ..staged(&[channel], &[true]) };
        both(&mut desk, &view, 2);
        assert_eq!((desk.done.as_slice(), desk.said.len()), (["apply 6 2".to_string()].as_slice(), 1 + words), "{:?}", desk.said);
    }
    // A newer one is offered: it is shown first, and a no leaves the one staged as it is.
    let mut desk = staged(&[7], &[false]);
    both(&mut desk, &view, 3);
    assert!(desk.done.is_empty() && desk.staged == 6 && desk.said("? DOWNLOAD VERSION 7") == 1, "{:?}", desk.said);
    // Another version came into the slot by the yes: refused, not applied.
    let mut desk = Bench { staged: 7, ..staged(&[6], &[true]) };
    desk.staged = 7;
    install(&mut desk, &view, 6, 3, false);
    assert!(desk.done.is_empty() && desk.said("HOLDS ANOTHER VERSION NOW") == 1, "{:?}", desk.said);
    // A release that writes the store anew takes a third yes, for the store (310-UPD-0066).
    let fresh = updates::View { staged: 0, ..view };
    for (answers, done) in [(vec![true, true, true], vec!["fetch 6", "apply 6 3"]), (vec![true, true, false], vec!["fetch 6"])] {
        let mut desk = Bench { layout: true, ..Bench::new(&[6], &answers) };
        both(&mut desk, &fresh, 3);
        assert_eq!(desk.done, done, "{:?}", desk.said);
        assert_eq!((desk.said("WHAT THE STORE KEEPS WOULD BE LOST"), desk.said("APPLY IT ALL THE SAME?")), (1, 1));
    }
}

#[test]
fn a_look_that_got_no_answer_is_tried_again_soon() {
    assert_eq!([0, 1, 2, 3, 4, 5, 6, 7, u32::MAX].map(updates::next), [30_000, 1000, 2000, 4000, 8000, 16_000, 30_000, 30_000, 30_000]);
}

#[test]
fn what_the_updater_found_is_kept_and_said() {
    use found::{mark, notice, read, said, text, Found};
    // The channel's version counts when it came from the source, holds, and is above the running one; never without a slot.
    assert_eq!(Found::new(b'A', 5, 6, true, 0), Found { offered: 6, staged: 0 });
    for (slot, version, current, staged) in [(b'A', 5, true, 0), (b'A', 4, true, 5), (b'A', 6, false, 0), (0, 6, true, 6)] {
        assert!(!Found::new(slot, 5, version, current, staged).any(), "{slot} {version} {current} {staged}");
    }
    for found in [Found::default(), Found { offered: 202612310900, staged: 0 }, Found { offered: 7, staged: 6 }] { assert_eq!(read(&text(&found)), Some(found)); }
    assert_eq!(read(""), Some(Found::default()));
    for bad in ["offered", "offered x", "offered 6 7", "running 5", "-1"] { assert_eq!(read(bad), None, "{bad}"); }
    let (new, both, ready) = (Found { offered: 7, staged: 0 }, Found { offered: 7, staged: 6 }, Found { offered: 7, staged: 7 });
    assert_eq!(notice(&new).unwrap(), "UPDATE: VERSION 7 CAN BE DOWNLOADED (update install SHOWS IT AND ASKS FIRST)");
    assert_eq!(notice(&both), notice(&new));
    assert_eq!(notice(&ready).unwrap(), "UPDATE: VERSION 7 IS DOWNLOADED AND NOT INSTALLED (update install ASKS FIRST)");
    assert_eq!(said(&ready), "Version 7 is downloaded: update install in the shell's window");
    assert_eq!((notice(&Found::default()), mark(&Found::default()), mark(&ready)), (None, None, Some(" UPDATE ")));
}

// The badges of nnd's clients (262-APP-0112, docs/nn/runtime.md section 1): none before nnd answered retire-all, the
// lowest free one first, and a badge back among the free ones only once its retirement is answered.
#[test]
fn a_badge_is_lent_after_retire_all_and_the_lowest_free_first() {
    use nnclients::{Badges, Held, CLIENTS};
    let mut b = Badges::new();
    assert_eq!(b.take(), None, "no badge before nnd answered retire-all");
    b.ready = true;
    assert_eq!(b.take(), Some(1));
    assert_eq!(b.state(1), Some(Held::Starting));
    b.lent(1, 40, 900);
    assert_eq!(b.take(), Some(2));
    b.lent(2, 41, 901);
    assert_eq!(b.state(1), Some(Held::Lent { pid: 40, copy: 900 }));
    assert_eq!(b.state(0), None);
    assert_eq!(b.state(CLIENTS as u16 + 1), None);
    for badge in 3..=CLIENTS as u16 { assert_eq!(b.take(), Some(badge)); }
    assert_eq!(b.take(), None, "every badge held: the start is refused");
}

#[test]
fn an_ended_programs_badge_is_owed_until_retired_then_reused() {
    use nnclients::{Badges, Held};
    let mut b = Badges::new();
    b.ready = true;
    for pid in [40, 41, 42] { let badge = b.take().unwrap(); b.lent(badge, pid, 900 + badge as usize); }
    let mut revoked = Vec::new();
    b.ended(&mut |pid| pid != 41, &mut |badge, pid, copy| revoked.push((badge, pid, copy)));
    assert_eq!(revoked, vec![(2, 41, 902)], "the copy of the program that ended goes to be revoked");
    assert_eq!(b.state(2), Some(Held::Owed));
    revoked.clear();
    b.ended(&mut |pid| pid != 41, &mut |badge, pid, copy| revoked.push((badge, pid, copy)));
    assert!(revoked.is_empty(), "an owed badge is not revoked again");
    assert_eq!(b.owed().collect::<Vec<_>>(), vec![2]);
    assert_eq!(b.take(), Some(4), "an owed badge is not taken");
    b.lent(4, 43, 904);
    b.retired(2);
    assert_eq!(b.state(2), None);
    assert_eq!(b.take(), Some(2), "a retired badge is reused, the lowest free first");
    b.retired(1);
    assert_eq!(b.state(1), Some(Held::Lent { pid: 40, copy: 901 }), "a lent badge is not freed by a retirement");
}

#[test]
fn a_failed_start_owes_its_badge_and_a_starting_one_is_not_ended() {
    use nnclients::{Badges, Held};
    let mut b = Badges::new();
    b.ready = true;
    let badge = b.take().unwrap();
    let mut asked = 0;
    b.ended(&mut |_| { asked += 1; false }, &mut |_, _, _| panic!("a start not committed has no program to end"));
    assert_eq!(asked, 0);
    b.owe(badge);
    assert_eq!(b.state(badge), Some(Held::Owed));
    assert_eq!(b.take(), Some(2), "a failed start's badge waits for its retirement");
    b.retired(badge);
    assert_eq!(b.take(), Some(1));
}

// A running program's question about a flow (000-APP-0120): only N, O, S and A answer it, Esc and Enter give the default
// no, and the words a program gives cannot move the cursor or draw a question of their own.
#[test]
fn a_flow_question_takes_four_keys_and_shows_the_programs_words_safely() {
    use flowask::{answer, question, shown, Answer};
    assert_eq!(answer(Some('n'), false, false), Some(Answer::No));
    assert_eq!(answer(Some('O'), false, false), Some(Answer::Once));
    assert_eq!(answer(Some('s'), false, false), Some(Answer::Session));
    assert_eq!(answer(Some('A'), false, false), Some(Answer::Always));
    assert_eq!(answer(None, true, false), Some(Answer::No), "Esc: no");
    assert_eq!(answer(None, false, true), Some(Answer::No), "Enter: the default, no");
    for c in ['y', 'x', '1', ' '] { assert_eq!(answer(Some(c), false, false), None, "{c:?} does not answer"); }
    assert_eq!(answer(None, false, false), None);
    // An escape sequence and a new line in the program's reason are shown as `?`, so it stays one line of the program's.
    let forged = "fetch\u{1b}[2K\rNETWORK: shell ASKS\n  A: ALWAYS";
    assert_eq!(shown(forged, 80), "fetch?[2K?NETWORK: shell ASKS?  A: ALWAYS");
    assert_eq!(shown("abcdef", 3), "abc…");
    let text = question("get", 42, "example.org", 443, "the page you named\u{7}");
    assert_eq!(text, "NETWORK: get (PID 42) ASKS TO REACH example.org:443\n  ITS REASON, IN ITS OWN WORDS: \"the page you named?\"\n  N: NO (THE DEFAULT)  O: ONCE  S: FOR THIS RUN  A: ALWAYS? ");
    assert!(!question("get", 42, "example.org", 443, "").contains("ITS REASON"), "no reason given: no line for it");
}

// 311-APP-0121: the words that may name a path on a store volume, for the program's read-only scope; vfs_server's
// volumes, a URL and a word without a volume name none.
#[test]
fn the_store_paths_a_programs_arguments_may_name() {
    use named::store_paths;
    let vfs = |v: &str| ["", "ram", "log", "models"].iter().any(|n| n.eq_ignore_ascii_case(v));
    let paths = |args| store_paths(args, &vfs).collect::<Vec<_>>();
    assert_eq!(paths("notes:"), [("notes:", "notes")]);
    assert_eq!(paths("-name *.txt notes:docs"), [("notes:docs", "notes")]);
    assert_eq!(paths("ram:a.txt photos:2026/a.jpg notes:b"), [("photos:2026/a.jpg", "photos"), ("notes:b", "notes")], "in order");
    assert_eq!(paths("ask:11.0.2.80:81:3 notes:"), [("notes:", "notes")], "a second colon: a program's word, not a path");
    // The TLS suite's words (LANDING 2026-11-04T0718Z): the first is no path; the second may be, and the block store says.
    assert!(paths("secret-put:token:secret.txt").is_empty());
    assert_eq!(paths("secret-get:token"), [("secret-get:token", "secret-get")]);
    assert_eq!(paths("my.notes_2-a:x"), [("my.notes_2-a:x", "my.notes_2-a")], "storefs's characters");
    assert!(paths("ram:a.txt RAM:b log:c models:d").is_empty(), "vfs_server's, in any case");
    assert!(paths("https://example.org/a:b http://x").is_empty(), "a URL is not a path");
    assert!(paths("docs/a:b :x 12345678901234567:y").is_empty(), "a slash before the colon, no name, too long a name");
    assert!(paths("a+b:c заметки:d a=b:c").is_empty(), "a name storefs does not take");
    assert!(paths("kernel.elf").is_empty());
    assert_eq!(named::store_name("Notes"), "fs/notes", "storefs ignores the case and writes it lower");
}

#[test]
fn the_machines_name_is_one_label_and_mindcore_when_none() {
    // 000-APP-0123: an RFC 1123 label, its capitals taken as small letters.
    use hostname::{label, read, shown, Source};
    assert_eq!(label("dexp"), Ok(String::from("dexp")));
    assert_eq!(label("DEXP-2"), Ok(String::from("dexp-2")));
    assert_eq!(label("a"), Ok(String::from("a")));
    assert_eq!(label(&"a".repeat(63)), Ok("a".repeat(63)));
    assert_eq!(label(&"a".repeat(64)), Err("LONGER THAN 63 CHARACTERS"));
    assert_eq!(label(""), Err("NO NAME"));
    for wrong in ["my_pc", "my.pc", "my pc", "имя", "a/b", "a:b"] { assert_eq!(label(wrong), Err("A CHARACTER OTHER THAN a-z 0-9 -"), "{}", wrong); }
    for wrong in ["-a", "a-", "-"] { assert_eq!(label(wrong), Err("A HYPHEN FIRST OR LAST"), "{}", wrong); }
    assert_eq!(label("9-lives"), Ok(String::from("9-lives")), "a digit first, as RFC 1123 allows");
    // The file: its label, a line end taken off; none, or no label, is mindcore and says why.
    assert_eq!(read(Some(b"dexp\n")), (String::from("dexp"), Source::File));
    assert_eq!(read(Some(b"dexp\r\n")), (String::from("dexp"), Source::File));
    assert_eq!(read(Some(b"dexp")), (String::from("dexp"), Source::File));
    assert_eq!(read(None), (String::from("mindcore"), Source::Missing));
    assert_eq!(read(Some(b"DEXP\n")), (String::from("mindcore"), Source::Invalid("CAPITAL LETTERS")), "the shell writes small letters");
    assert_eq!(read(Some(b"two\nlines\n")), (String::from("mindcore"), Source::Invalid("A CHARACTER OTHER THAN a-z 0-9 -")));
    assert_eq!(read(Some(b"")), (String::from("mindcore"), Source::Invalid("NO NAME")));
    assert_eq!(read(Some(b"\xff")), (String::from("mindcore"), Source::Invalid("NOT UTF-8")));
    assert_eq!(hostname::text("dexp"), "dexp\n");
    assert_eq!(shown("dexp", Source::File), "THE MACHINE'S NAME: dexp (data/machine/name)");
    assert_eq!(shown("mindcore", Source::Missing), "THE MACHINE'S NAME: mindcore (NONE SET: NO data/machine/name; HOSTNAME <NAME> SETS ONE)");
    assert_eq!(hostname::changed("mindcore", "dexp"), "[SHELL] THE MACHINE'S NAME: mindcore -> dexp");
    // Who may: anyone reads it at once; a program's client is asked to set it, the link in developer mode sets it at once.
    use clients::{taken_by, Client, Taken};
    assert_eq!(taken_by("hostname", Client::Program), Taken::Now);
    assert_eq!(taken_by("hostname dexp", Client::Program), Taken::Asked);
    assert_eq!(taken_by("hostname dexp", Client::Link), Taken::Now);
    assert_eq!(taken_by("hostname dexp", Client::LinkConsole), Taken::Now);
}

#[test]
fn a_start_gets_the_wifi_client_its_bits_ask_for() {
    // 550-APP-0124: the reading client for REQUEST_WIFI_READ alone, the changing one for REQUEST_WIFI (with or without
    // the other bit); none without a station or without `wifi` declared in a script.
    use wifilend::{lend, Lend};
    assert_eq!(lend(false, true, true, true), Lend::Reading);
    assert_eq!(lend(true, false, true, true), Lend::Changing);
    assert_eq!(lend(true, true, true, true), Lend::Changing, "both bits: the changing one");
    assert_eq!(lend(false, false, true, true), Lend::None);
    for (change, read) in [(true, false), (false, true), (true, true)] {
        assert_eq!(lend(change, read, false, true), Lend::None, "no station");
        assert_eq!(lend(change, read, true, false), Lend::None, "a script without `wifi`");
    }
}

#[test]
fn a_scripts_wait_answers_a_question_with_the_serial_lines_bytes() {
    // 000-APP-0125: in a script's wait the shell's decoder does not run, so the question reads bytes: N, O, S, A in
    // either case, Esc and Enter as no; a control byte is no key, and is held back.
    use flowask::{answer, byte_key, Answer};
    let answered = |byte: u8| byte_key(byte).and_then(|(ch, escape, enter)| answer(ch, escape, enter));
    assert_eq!([answered(b'n'), answered(b'O'), answered(b's'), answered(b'A')], [Some(Answer::No), Some(Answer::Once), Some(Answer::Session), Some(Answer::Always)]);
    assert_eq!([answered(0x1B), answered(b'\r'), answered(b'\n')], [Some(Answer::No); 3], "Esc and Enter: no, the default");
    assert_eq!(answered(b'x'), None, "another character: held back");
    assert_eq!(byte_key(0x03), None, "Ctrl+C is no key here: the question keeps the script from stopping");
}

#[test]
fn a_secret_line_is_typed_with_no_echo_and_wiped() {
    // 000-APP-0126: printable characters kept, Backspace takes off one character (UTF-8 too), Enter ends the line, Esc
    // and Ctrl+C refuse it; other keys and control characters change nothing; past 256 bytes nothing more is kept.
    use secret::{Line, Step, MAX};
    let mut line = Line::new();
    let typed = |line: &mut Line, text: &str| for c in text.chars() { assert_eq!(line.key(Some(c), false, false, false), Step::Going); };
    typed(&mut line, "pa\u{0436}s");
    assert_eq!(line.bytes(), "pa\u{0436}s".as_bytes());
    assert_eq!(line.key(None, false, false, true), Step::Going);
    assert_eq!(line.key(None, false, false, true), Step::Going, "the two bytes of \u{0436} go together");
    assert_eq!(line.bytes(), b"pa");
    assert_eq!(line.key(Some('\t'), false, false, false), Step::Going);
    assert_eq!(line.key(None, false, false, false), Step::Going, "a key with no character");
    assert_eq!(line.bytes(), b"pa", "a control character is not kept");
    assert_eq!(line.key(None, false, true, false), Step::Done);
    assert_eq!(line.key(None, true, false, false), Step::Refused);
    assert_eq!(line.key(Some('\u{3}'), false, false, false), Step::Refused, "Ctrl+C");
    for _ in 0..3 { line.key(None, false, false, true); }
    assert!(line.bytes().is_empty(), "Backspace on an empty line does nothing");
    typed(&mut line, &"x".repeat(MAX + 10));
    assert_eq!(line.bytes().len(), MAX);
    typed(&mut line, "\u{0436}");
    assert_eq!(line.bytes().len(), MAX, "a character that does not fit whole is not kept");
    line.wipe();
    assert!(line.bytes().is_empty());
    // The shell's prompt names the program and its PID, and shows the program's words made safe.
    assert_eq!(secret::prompt("get", 42, "PASSWORD FOR bob"), "SECRET FOR get (PID 42), TYPED WITH NO ECHO (ENTER ENDS IT, ESC REFUSES IT): PASSWORD FOR bob ");
    assert!(!secret::prompt("get", 42, "a\u{1b}[2Jb").contains('\u{1b}'), "no escape sequence of the program's reaches the console");
}

#[test]
fn keystores_passphrase_is_typed_in_steps_and_checked_before_it_is_sent() {
    // 308-APP-0130: each line typed with no echo; the boot's one sent once it is 8 to 128 bytes; a new one asked after
    // the one set (empty when none is), then again, and sent only when the two match; Esc wipes every line.
    use passphrase::{length, on_line, prompt, Ask, Next, Typing, MAX, MIN};
    fn typed(typing: &mut Typing, text: &str) -> Next {
        for c in text.chars() { assert_eq!(typing.key(Some(c), false, false, false), Next::Going); }
        typing.key(None, false, true, false)
    }
    // The boot's: out of 8 to 128 bytes it is told at once, nothing sent; UTF-8 counts in bytes.
    let mut boot = Typing::new(Ask::Unlock);
    assert_eq!(typed(&mut boot, "short"), Next::Ask(Ask::Unlock, Some("(NOT TAKEN: SHORTER THAN 8 BYTES)")));
    assert!(boot.line.bytes().is_empty(), "a line not taken is wiped");
    assert_eq!(typed(&mut boot, &"x".repeat(MAX + 1)), Next::Ask(Ask::Unlock, Some("(NOT TAKEN: LONGER THAN 128 BYTES)")));
    assert_eq!(typed(&mut boot, "\u{0436}\u{0436}\u{0436}\u{0436}"), Next::Unlock, "4 Cyrillic letters are 8 bytes");
    assert_eq!(boot.line.bytes(), "\u{0436}\u{0436}\u{0436}\u{0436}".as_bytes());
    boot.wipe();
    assert!(boot.line.bytes().is_empty());
    assert_eq!((length(&[b'a'; MIN - 1]).is_some(), length(&[b'a'; MIN]), length(&[b'a'; MAX]), length(&[b'a'; MAX + 1]).is_some()), (true, None, None, true));
    // A first one: the one set is Enter alone; the new one checked, then typed again.
    let mut first = Typing::new(Ask::Old);
    assert_eq!(typed(&mut first, ""), Next::Ask(Ask::New, None));
    assert!(!first.changes());
    assert_eq!(typed(&mut first, "1234567"), Next::Ask(Ask::New, Some("(NOT TAKEN: SHORTER THAN 8 BYTES)")));
    assert_eq!(typed(&mut first, "correct horse"), Next::Ask(Ask::Again, None));
    assert_eq!(typed(&mut first, "correct h0rse"), Next::Ask(Ask::New, Some("(THE TWO DIFFER: THE NEW ONE AGAIN, TWICE)")));
    assert!(first.new.bytes().is_empty(), "the new one typed again from the start");
    assert_eq!(typed(&mut first, "correct horse"), Next::Ask(Ask::Again, None));
    assert_eq!(typed(&mut first, "correct horse"), Next::Set);
    assert_eq!((first.old.bytes(), first.new.bytes(), first.line.bytes()), (&b""[..], &b"correct horse"[..], &b""[..]));
    // A change: the one set is typed; a short one there is told, as keystore never sealed under it.
    let mut change = Typing::new(Ask::Old);
    assert_eq!(typed(&mut change, "abc"), Next::Ask(Ask::Old, Some("(NOT TAKEN: SHORTER THAN 8 BYTES)")));
    assert_eq!(typed(&mut change, "correct horse"), Next::Ask(Ask::New, None));
    assert!(change.changes());
    assert_eq!(typed(&mut change, "battery staple"), Next::Ask(Ask::Again, None));
    // Esc, or Ctrl+C, at any step: nothing sent, every line wiped.
    assert_eq!(change.key(None, true, false, false), Next::Cancelled);
    assert!(change.old.bytes().is_empty() && change.new.bytes().is_empty() && change.line.bytes().is_empty());
    let mut again = Typing::new(Ask::Unlock);
    assert_eq!(again.key(Some('a'), false, false, false), Next::Going);
    assert_eq!(again.key(Some('\u{3}'), false, false, false), Next::Cancelled);
    assert!(again.line.bytes().is_empty());
    // The prompts say there is no echo; none names a passphrase.
    for ask in [Ask::Unlock, Ask::Old, Ask::New, Ask::Again] { assert!(prompt(ask).contains("NO ECHO"), "{:?}", ask); }
    assert!(prompt(Ask::Old).contains("ENTER ALONE WHEN NONE IS SET YET"));
    // A passphrase typed on the line by mistake stays out of the history; `passphrase` alone goes in.
    assert!(on_line("passphrase correct horse") && on_line("  PASSPHRASE x"));
    assert!(!on_line("passphrase") && !on_line("passphrase   ") && !on_line("passphrases x") && !on_line("help passphrase"));
}

#[test]
fn voice_control_at_the_shells_start_is_kept_in_voice_conf() {
    // 000-APP-0052: `voice enable` writes voice on's words after `on`; the file read back gives them, and a line voice on
    // would not take, `off` or none leave voice control off.
    use voiceconf::{parse, render, words_ok};
    assert_eq!(render(""), "# voice control at the shell's start (000-APP-0052); `voice disable` removes this file\non\n");
    assert_eq!(parse(&render("")), Some(""));
    assert_eq!(parse(&render("--wav voice.wav 30")), Some("--wav voice.wav 30"));
    assert_eq!(parse("\n# a note\n  on --wav x.wav  \n"), Some("--wav x.wav"));
    for text in ["", "# on\n", "off\n", "onward\n", "on --wav\n", "on 0\n", "on 3601\n", "on --wav a b c\n", "on --x\n"] {
        assert_eq!(parse(text), None, "{:?}", text);
    }
    for words in ["", "--wav voice.wav", "--wav voice.wav 10", "60"] { assert!(words_ok(words), "{:?}", words); }
    for words in ["--wav", "--wav -x", "10 20", "abc", &format!("--wav {}", "f".repeat(64))] { assert!(!words_ok(words), "{:?}", words); }
}

#[test]
fn keystores_wait_after_wrong_passphrases_is_said() {
    // 308-APP-0130 (keystore.wit 1.6): no wait after the first two wrong ones in a row, then 1 s, doubling up to 60 s;
    // `budget` after the shell restarted, which counted none, keeps a wait too; an opened one starts the count again.
    use passphrase::{set, unlocked, wait_ms, Refusal, Tries};
    assert_eq!((1..=11).map(wait_ms).collect::<Vec<_>>(), [0, 0, 1000, 2000, 4000, 8000, 16000, 32000, 60000, 60000, 60000]);
    let mut tries = Tries::default();
    assert_eq!(tries.denied(10_000), "(WRONG: 1 IN A ROW)");
    assert_eq!(tries.left(10_000), 0);
    assert_eq!(tries.denied(11_000), "(WRONG: 2 IN A ROW)");
    assert_eq!(tries.denied(12_000), "(WRONG: 3 IN A ROW; keystore TAKES THE NEXT TRY IN 1 S)");
    assert_eq!(tries.left(12_400), 600);
    assert_eq!(tries.denied(13_000), "(WRONG: 4 IN A ROW; keystore TAKES THE NEXT TRY IN 2 S)");
    tries.opened();
    assert_eq!(tries, Tries::default());
    let mut restarted = Tries::default();
    assert_eq!(restarted.budget(5_000), "(TOO SOON AFTER A WRONG ONE: keystore TAKES THE NEXT TRY IN 1 S)");
    assert_eq!((restarted.wrong, restarted.left(5_000)), (3, 1000));
    assert!(unlocked(Ok(())).starts_with("(OPENED"));
    assert!(set(Ok(()), false).starts_with("(SET") && set(Ok(()), true).starts_with("(CHANGED"));
    assert!(set(Err(Refusal::Denied), true).starts_with("(NOT CHANGED: THAT IS NOT THE ONE SET"));
    assert!(set(Err(Refusal::Denied), false).starts_with("(NOT SET: ONE IS SET ALREADY"));
}

#[test]
fn nn_run_reads_rows_and_shows_outputs() {
    // 262-APP-0112: a model ID of 64 hex digits; a file's rows of the model's width, apart by spaces, tabs or commas,
    // empty lines and `#` lines skipped, the first wrong line named; the rows a job carries; outputs as text.
    use nnrows::{id, per_job, row_text, rows, run_file, short, encode, rate, CALL_BYTES};
    let hex = "1b23aaf4baa75fa146ee8618ea1f7e0e64699c1ea2ee7cf27eeb8bc83f0c1bee";
    let parsed = id(hex).unwrap();
    assert_eq!((parsed[0], parsed[31]), (0x1b, 0xee));
    assert_eq!(short(&parsed), "1b23aaf4baa75fa1…");
    assert_eq!(id(&hex[1..]), None, "63 digits");
    assert_eq!(id(&hex.replace('b', "g")), None, "not hex");
    assert_eq!(run_file("run 00 rows.txt"), Some("rows.txt"));
    assert_eq!(run_file("run 00"), None);
    assert_eq!(run_file("load a b"), None);
    assert_eq!(rows("# inputs\n1 2 3\n\n-0.5,\t2e-3, 4\n", 3), Ok(vec![1.0, 2.0, 3.0, -0.5, 0.002, 4.0]));
    assert_eq!(rows("1 2\n", 3), Err(String::from("LINE 1: 2 NUMBERS, THE MODEL TAKES 3")));
    assert_eq!(rows("1 2 3\n1 x 3\n", 3), Err(String::from("LINE 2: x IS NOT A NUMBER")));
    assert_eq!(rows("1 inf 3\n", 3), Err(String::from("LINE 1: inf IS NOT A FINITE NUMBER")));
    assert_eq!(rows("NaN 1 1\n", 3), Err(String::from("LINE 1: NaN IS NOT A FINITE NUMBER")));
    assert_eq!(rows("", 3), Ok(vec![]));
    // The model's 256 rows; a call's 60 KiB of input or of output rows, whichever holds fewer; none that fits.
    assert_eq!(per_job(256, 3, 2), 256);
    assert_eq!(per_job(256, 4096, 2), CALL_BYTES / (4096 * 8));
    assert_eq!(per_job(256, 2, 8000), 0);
    assert_eq!(row_text(&encode(&[0.1, -2.0, 1e-7])), "0.1 -2 0.0000001");
    assert_eq!(rate(256, 100), 2560);
    assert_eq!(rate(5, 0), 5000, "under a millisecond counts as one");
}

#[test]
fn volume_and_mic_read_their_words_and_keep_the_levels() {
    // 000-APP-0076, 000-APP-0077: the words; the dB of a per cent as audio_gw takes it; data/sound.conf read and written,
    // a damaged line skipped and the rest kept.
    use sound::{db, mic, parse, qdb, render, volume, Amp, Kept, Mic, Volume};
    assert_eq!(volume(""), Ok(Volume::Show));
    assert_eq!(volume("50"), Ok(Volume::Set(50)));
    assert_eq!(volume("0"), Ok(Volume::Set(0)));
    assert_eq!(volume("100"), Ok(Volume::Set(100)));
    assert_eq!(volume("MUTE"), Ok(Volume::Mute(true)));
    assert_eq!(volume("unmute"), Ok(Volume::Mute(false)));
    for wrong in ["101", "loud", "-5", "50 60", "5.5", "0100"] { assert!(volume(wrong).is_err(), "{}", wrong); }
    assert_eq!(mic("60"), Ok(Mic::Set(60)));
    assert_eq!(mic("boost on"), Ok(Mic::Boost(true)));
    assert_eq!(mic("BOOST OFF"), Ok(Mic::Boost(false)));
    assert!(mic("boost").is_err() && mic("boost maybe").is_err() && mic("200").is_err());
    // AC'97's master: 32 settings, 1.5 dB apart, 0 dB at the top; its record gain: 16, 0 dB at the bottom.
    let master = Amp { steps: 32, step_qdb: 6, zero: 31 };
    let record = Amp { steps: 16, step_qdb: 6, zero: 0 };
    assert_eq!((qdb(100, master), qdb(0, master), qdb(50, master)), (0, -186, -90));
    assert_eq!((qdb(0, record), qdb(100, record)), (0, 90));
    assert_eq!((db(-90), db(0), db(90), db(-1)), ("-22.50 DB".to_string(), "0.00 DB".to_string(), "+22.50 DB".to_string(), "-0.25 DB".to_string()));
    assert_eq!(sound::volume_line(50, false, master, false), "VOLUME 50 % (-22.50 DB OF 32 SETTINGS), NOT MUTED");
    assert_eq!(sound::mic_line(100, true, 80, record, false), "MIC 100 % (+22.50 DB OF 16 SETTINGS), BOOST ON (+20.00 DB)");
    assert_eq!(sound::mic_line(0, false, 0, record, true), "MIC 0 % (0.00 DB OF 16 SETTINGS, SCALED BY THE GATEWAY: NO AMPLIFIER), NO BOOST");
    let kept = Kept { volume: Some(50), muted: Some(false), gain: Some(60), boost: Some(true) };
    assert_eq!(parse(&render(&kept)), kept);
    assert_eq!(parse("volume 30\nmuted perhaps\ngain 700\n# a note\nboost off\nnoise 9\n"), Kept { volume: Some(30), muted: None, gain: None, boost: Some(false) });
    assert_eq!(parse(""), Kept::default());
    assert_eq!(render(&Kept { volume: Some(40), ..Kept::default() }).lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>(), vec!["volume 40"]);
}

#[test]
fn ip_names_a_card_out_of_use() {
    // 550-APP-0129: after the card's kind, DOWN, PREFERRED and DEFAULT as before (550-APP-0085), then OFF for a card the
    // policy took out of use, a bit each in socket.wit 2.11's `withdrawn`.
    use netstat::{card_words, off};
    assert_eq!(card_words(false, false, false, false, true), " WIRED OFF");
    assert_eq!(card_words(true, false, true, true, false), " WI-FI PREFERRED DEFAULT");
    assert_eq!(card_words(false, true, false, false, true), " WIRED DOWN OFF");
    assert_eq!(card_words(false, false, false, true, false), " WIRED DEFAULT");
    assert!(off(0b01, 0) && !off(0b01, 1) && off(0b10, 1) && !off(0, 0));
    assert!(!off(0xFF, 8), "no ninth card");
}

// The parser the gateway uses, as the shell calls it (shell/src/policyctl.rs).
fn policy_check(text: &str) -> Result<u16, (u16, &'static str)> {
    policy::Policy::parse(text.as_bytes()).map(|p| p.rules()).map_err(|e| (e.line, policyedit::why(&format!("{:?}", e.kind))))
}

#[test]
fn effector_policy_edits_one_rule_and_never_writes_a_refused_policy() {
    // 801-APP-0140: `effector policy [show | allow <line> | deny <line>]`.
    use policyedit::{edit, parse, Asked, Change};
    assert_eq!(parse("policy"), Ok(Asked::Show));
    assert_eq!(parse("POLICY show"), Ok(Asked::Show));
    assert_eq!(parse("policy allow update   apply"), Ok(Asked::Allow("update   apply")));
    assert_eq!(parse("policy deny reboot"), Ok(Asked::Deny("reboot")));
    for wrong in ["", "policy allow", "policy deny", "policy edit x", "setup https://x", "policy show more"] { assert_eq!(parse(wrong), Err(policyedit::USAGE), "{:?}", wrong); }
    let current = "# the bench\neffector-policy 1\nagent on\nservice sysmon restart\nupdate check\n";
    // A rule with a new key is added at the end; one with the same key takes the old one's place; comments stay.
    let (text, change, rules) = edit(Some(current), Asked::Allow("reboot  on"), policy_check).unwrap();
    assert_eq!((text.as_str(), change, rules), ("# the bench\neffector-policy 1\nagent on\nservice sysmon restart\nupdate check\nreboot on\n", Change::Added("reboot on".into()), 4));
    let (text, change, _) = edit(Some(current), Asked::Allow("update apply"), policy_check).unwrap();
    assert_eq!(text, "# the bench\neffector-policy 1\nagent on\nservice sysmon restart\nupdate apply\n");
    assert_eq!(change, Change::Replaced { old: "update check".into(), new: "update apply".into() });
    // A service's rule is its own name's: another service is added, the same one replaced.
    let (text, _, _) = edit(Some(current), Asked::Allow("service blockstore start"), policy_check).unwrap();
    assert!(text.contains("service sysmon restart\n") && text.ends_with("service blockstore start\n"), "{}", text);
    let (text, _, _) = edit(Some(current), Asked::Allow("service sysmon start,stop"), policy_check).unwrap();
    assert!(text.contains("service sysmon start,stop\n") && !text.contains("restart"), "{}", text);
    // Deny takes the rule out by its key (and name), whatever its value.
    let (text, change, rules) = edit(Some(current), Asked::Deny("update"), policy_check).unwrap();
    assert_eq!((text.as_str(), change, rules), ("# the bench\neffector-policy 1\nagent on\nservice sysmon restart\n", Change::Removed("update check".into()), 2));
    assert_eq!(edit(Some(current), Asked::Deny("service sysmon"), policy_check).unwrap().0, "# the bench\neffector-policy 1\nagent on\nupdate check\n");
    assert!(edit(Some(current), Asked::Deny("reboot on"), policy_check).unwrap_err().contains("NO RULE reboot on TO DENY"));
    // Never a policy the gateway would refuse: an unknown key, a wrong word, a protected service, the header.
    // (`update everything` takes update check's place, line 5; the others are added as line 6.)
    for (line, at, why) in [("turbo on", 6, "A KEY THE GRAMMAR DOES NOT KNOW"), ("update everything", 5, "A RULE'S WORDS ARE WRONG"), ("service shell restart", 6, "A PROTECTED NAME OR TREE")] {
        let refused = edit(Some(current), Asked::Allow(line), policy_check).unwrap_err();
        assert!(refused.starts_with(&format!("EFFECTOR POLICY: NOT CHANGED: THE NEW POLICY WOULD BE REFUSED AT LINE {} ", at)) && refused.contains(why), "{}: {}", line, refused);
    }
    assert!(edit(Some(current), Asked::Allow("effector-policy 2"), policy_check).unwrap_err().contains("NOT A RULE"));
    assert!(edit(Some(current), Asked::Allow("# a note"), policy_check).unwrap_err().contains("NOT A COMMENT"));
    // No file: one is written new, with its first line; a file that is refused now is edited only into one that parses.
    let (text, _, rules) = edit(None, Asked::Allow("agent on"), policy_check).unwrap();
    assert_eq!((text.as_str(), rules), ("effector-policy 1\nagent on\n", 1));
    let broken = "effector-policy 1\nagent on\nturbo on\n";
    assert!(edit(Some(broken), Asked::Allow("reboot on"), policy_check).unwrap_err().contains("REFUSED AT LINE 3"));
    assert_eq!(edit(Some(broken), Asked::Deny("turbo"), policy_check).unwrap().0, "effector-policy 1\nagent on\n");
    // CRLF lines are read as the parser reads them.
    assert_eq!(edit(Some("effector-policy 1\r\nagent on\r\n"), Asked::Allow("reboot on"), policy_check).unwrap().0, "effector-policy 1\nagent on\nreboot on\n");
    // The text: the question, the line after an edit, the state below the file.
    assert!(policyedit::question("update apply").starts_with("ALLOW `update apply` IN THE EFFECTOR POLICY?"));
    use policyedit::Reload;
    assert_eq!(policyedit::done(&Change::Replaced { old: "update check".into(), new: "update apply".into() }, 3, Reload::Read(3)),
               "EFFECTOR POLICY: update apply (WAS update check); 3 RULES, KEPT IN data/effector/policy. THE GATEWAY READ IT: 3 RULES");
    assert!(policyedit::done(&Change::Removed("reboot on".into()), 2, Reload::NoClient).contains("- reboot on; 2 RULES") );
    assert!(policyedit::done(&Change::Added("reboot on".into()), 2, Reload::NoClient).ends_with("THE GATEWAY READS IT AT ITS NEXT START (A RESTART, OR A MODE TURNED OFF AND ON); INIT'S OWN CHECKS AT ONCE"));
    assert!(policyedit::done(&Change::Added("reboot on".into()), 2, Reload::NotRunning).ends_with("THE GATEWAY DOES NOT RUN (NO MODE IS ON): IT READS IT WHEN IT STARTS"));
    assert!(policyedit::done(&Change::Added("reboot on".into()), 2, Reload::Refused("NOT AS ITS OWNER")).ends_with("THE GATEWAY DID NOT READ IT (NOT AS ITS OWNER): IT READS IT AT ITS NEXT START"));
    assert!(policyedit::done(&Change::Added("reboot on".into()), 2, Reload::NoAnswer).contains("DID NOT ANSWER IN 2 S"));
    assert_eq!(policyedit::state(true, policy_check(current)), "THE POLICY PARSES: 3 RULES");
    assert_eq!(policyedit::state(true, policy_check(broken)), "THE POLICY IS REFUSED AT LINE 3 (A KEY THE GRAMMAR DOES NOT KNOW): THE GATEWAY ALLOWS NOTHING");
    assert!(policyedit::state(false, Ok(0)).starts_with("NO data/effector/policy: THE GATEWAY ALLOWS NOTHING"));
}

#[test]
fn a_boot_services_line_that_ends_its_grant_is_named_before_it_is_added() {
    // 801-APP-0143: init takes a boot service's grant once a boot and nothing renews it (docs/network/policy.md).
    use grantterm::{note, TERM_MAX, VOLUME_MAX};
    let services = ["init", "timed", "updater", "effector", "shell"];
    // The defaults (3600 s, 16 MiB) and a short term end the agent's network; the note names the line that lasts.
    let n = note("effector 203.0.113.7 tcp 443", &services).expect("the defaults end it");
    assert!(n.starts_with("NOTE: EFFECTOR IS A BOOT SERVICE: INIT TAKES ITS GRANT ONCE A BOOT AND NOTHING RENEWS IT, SO THIS LINE ENDS ITS NETWORK AFTER 3600 S OR 16777216 BYTES"), "{}", n);
    assert!(n.ends_with(&format!("NETPOLICY ADD effector 203.0.113.7 tcp 443 {} {}", TERM_MAX, VOLUME_MAX)), "{}", n);
    assert!(note("effector 10.0.2.2 tcp 9 600 1000", &services).unwrap().contains("AFTER 600 S OR 1000 BYTES"));
    assert!(note("timed 192.0.2.10 udp 123 4294967295", &services).unwrap().contains("AFTER 4294967295 S OR 16777216 BYTES"), "the volume alone short");
    // No port: any port (0) in the line that lasts.
    assert!(note("updater releases.example tcp", &services).unwrap().ends_with(&format!("NETPOLICY ADD updater releases.example tcp 0 {} {}", TERM_MAX, VOLUME_MAX)));
    // The longest term and volume, a program the shell starts, and lines that grant no flow: nothing to say.
    assert_eq!(note(&format!("effector 203.0.113.7 tcp 443 {} {}", TERM_MAX, VOLUME_MAX), &services), None);
    assert_eq!(note("fetch example.org tcp 80 60", &services), None);
    for line in ["default card 1", "card 2 off", "effector", "effector host"] { assert_eq!(note(line, &services), None, "{}", line); }
    // The other forms: browse and listen, their term after their ports and networks.
    assert!(note("browse effector public tcp 443 600", &services).unwrap().ends_with(&format!("NETPOLICY ADD browse effector public tcp 443 {} {}", TERM_MAX, VOLUME_MAX)));
    assert!(note("listen shell tcp 22 from 10.0.0.0/8", &services).unwrap().contains("AFTER 3600 S"));
    assert_eq!(note(&format!("listen shell tcp 22 from 10.0.0.0/8 {} {}", TERM_MAX, VOLUME_MAX), &services), None);
    // A term that is not a number is the broker's to refuse.
    assert_eq!(note("effector 10.0.2.2 tcp 443 soon", &services), None);
}

#[test]
fn install_lists_shows_and_names_what_failed() {
    use installer::*;
    // 352-APP-0157: `install` alone lists, `install N` installs, anything else is the usage.
    assert_eq!((parse(""), parse(" 2 "), parse("x"), parse("1 2")), (Ok(Asked::List), Ok(Asked::Disk(2)), Err(USAGE), Err(USAGE)));
    let blank = Disk { number: 1, bus: 3, model: "", mib: 512, signature: "EMPTY", partitions: 0, words: "VIRTIO 512 EMPTY", refusal: 0 };
    assert_eq!(line(&blank), "   1  VIRTIO  512 MIB  EMPTY  TO INSTALL: INSTALL 1, THEN TYPE VIRTIO 512 EMPTY");
    assert_eq!(shown(&blank), "INSTALL: DISK 1: VIRTIO, 512 MIB, EMPTY");
    let used = Disk { number: 2, bus: 1, model: "Samsung SSD 860", mib: 476940, signature: "1A2B3C4D", partitions: 3, words: "AHCI 476940 1A2B", refusal: 0 };
    assert_eq!(shown(&used), "INSTALL: DISK 2: AHCI Samsung SSD 860, 476940 MIB, MBR 1A2B3C4D, 3 PARTITIONS: ITS 3 PARTITIONS AND ALL THEIR FILES ARE ERASED");
    assert_eq!(erase_question(&used), "ERASE THE 3 PARTITIONS OF DISK 2?");
    assert!(words_match("ahci 476940 1a2b", used.words) && words_match("  AHCI   476940 1A2B ", used.words));
    assert!(!words_match("AHCI 476940", used.words) && !words_match("AHCI 476940 1A2C", used.words) && !words_match("", used.words));
    let live = Disk { number: 0, bus: 2, model: "", mib: 1024, signature: "0BADC0DE", partitions: 1, words: "USB 1024 0BAD", refusal: 1 };
    assert_eq!(line(&live), "   0  USB  1024 MIB  MBR 0BADC0DE, 1 PARTITION  REFUSED: THE MEDIUM THIS LIVE SYSTEM BOOTED FROM");
    assert_eq!((refusal(0), refusal(3), refusal(9)), (None, Some("PAST 2 TIB, WHERE A GPT IS NEEDED (NOT MADE YET)"), Some("REFUSED FOR A REASON THIS SHELL DOES NOT KNOW")));
    assert_eq!((bus(0), bus(4), bus(5), bus(77)), ("ATA", "NVME", "OTHER", "OTHER"));
    // An error before the writing leaves the disk as it was; one in the writing leaves it with no ESP's entry.
    assert_eq!(error(3), "INSTALL: NOT INSTALLED: THE WORDS TYPED ARE NOT THE DISK'S");
    assert_eq!(error(7), "INSTALL: NOT INSTALLED: COPYING THE BOOT VOLUME FAILED. THE DISK HAS NO ESP: INSTALL AGAIN");
    for code in 0..=4 { assert!(!error(code).contains("NO ESP"), "{code}"); }
    for code in 5..=15 { assert!(error(code).ends_with("THE DISK HAS NO ESP: INSTALL AGAIN"), "{code}"); }
    assert_eq!(layout(1, 0x1A2B3C4D, [(2048, 196608), (198656, 65536), (264192, 784384)]),
               "INSTALL: DONE ON DISK 1, MBR 1A2B3C4D: THE ESP AT SECTOR 2048 (196608 SECTORS), MIND LOG AT 198656 (65536), THE STORE AT 264192 (784384). TAKE THE LIVE MEDIUM OUT AND RESTART TO BOOT IT");
}

#[test]
fn the_desks_screens_and_their_places() {
    use screens::*;
    // 177-APP-0094: `screen place NAME SIDE OTHER [start|end]`, the names in the case typed, the words in any.
    let place = |name: &str, side, other: &str, align| Place { name: String::from(name), side, other: String::from(other), align };
    assert_eq!(parse("place HDMI-A-1 right-of boot"), Ok(Asked::Place(place("HDMI-A-1", Side::RightOf, "boot", Align::Start))));
    assert_eq!(parse("PLACE DP-2 Below HDMI-A-1 END"), Ok(Asked::Place(place("DP-2", Side::Below, "HDMI-A-1", Align::End))));
    assert_eq!(parse("place second above boot start"), Ok(Asked::Place(place("second", Side::Above, "boot", Align::Start))));
    assert_eq!((parse("place DP-2 beside boot"), parse("place DP-2 left-of boot middle"), parse("place DP-2 left-of"), parse("place DP-2 left-of boot end now")), (Err(USAGE), Err(USAGE), Err(USAGE), Err(USAGE)));
    assert_eq!((parse("place HDMI_A_1 left-of boot"), parse("place DP-2 left-of seventeen-letters"), parse("place DP-2 left-of дисплей")), (Err(NAME_RULE), Err(NAME_RULE), Err(NAME_RULE)));
    assert!(good_name("sixteen-letters1") && !good_name("") && !good_name("a b"));
    // The file: a screen's earlier line replaced where it stood, later ones dropped; every other line kept.
    let dp = place("DP-2", Side::RightOf, "boot", Align::Start);
    let hdmi = place("HDMI-A-1", Side::LeftOf, "DP-2", Align::End);
    let kept = "# the screens\nmode first 1920x1080\nsecond keep\nplace DP-2 below boot start\noutput second light\nplace DP-2 above boot\n";
    assert_eq!(with_place(kept, &dp), "# the screens\nmode first 1920x1080\nsecond keep\nplace DP-2 right-of boot start\noutput second light\n");
    assert_eq!(with_place("second stretch\n", &hdmi), "second stretch\nplace HDMI-A-1 left-of DP-2 end\n", "added when none was there");
    assert_eq!(with_place("", &dp), "# The screens (177): where each stands on the desk; screen place sets it\nplace DP-2 right-of boot start\n");
    assert_eq!(with_place("place dp-2 below boot\n", &dp), "place dp-2 below boot\nplace DP-2 right-of boot start\n", "names apart by case, as the compositor's");
    // Read back in the file's order, a broken line left out; the fit's reading unchanged by them.
    let both = with_place(&with_place(kept, &dp), &hdmi);
    assert_eq!(places(&both), vec![dp.clone(), hdmi.clone()]);
    assert_eq!(places("place DP-2 beside boot\nplace DP_2 below boot\nplace HDMI-A-1 above boot # mine\nplaces x\n"), vec![place("HDMI-A-1", Side::Above, "boot", Align::Start)]);
    assert_eq!(read(&both), Some(Fit::Keep));
    assert_eq!(read(&updated(&both, Fit::Stretch)), Some(Fit::Stretch));
    assert_eq!(places(&updated(&both, Fit::Stretch)), vec![dp.clone(), hdmi.clone()], "a fit keeps the places");
    // Its words.
    let shown = [Shown { name: "boot", width: 1920, height: 1080, x: 0, y: 0, first: true }, Shown { name: "HDMI-A-1", width: 1366, height: 768, x: 1920, y: 0, first: false }];
    assert_eq!(desk(&shown, 3286, 1080, 4), vec!["SCREEN: THE DESK 3286X1080, GENERATION 4: 2 SCREENS", "SCREEN: boot 1920X1080 AT 0,0, THE FIRST", "SCREEN: HDMI-A-1 1366X768 AT 1920,0"]);
    assert_eq!(desk(&shown[..1], 1920, 1080, 1)[0], "SCREEN: THE DESK 1920X1080, GENERATION 1: 1 SCREEN");
    assert_eq!(placed(&hdmi, Ok(())), "SCREEN: HDMI-A-1 LEFT-OF DP-2, END: KEPT IN data/displays.txt");
    assert_eq!(placed(&dp, Err("READ-ONLY DEVICE")), "SCREEN: DP-2 RIGHT-OF boot, START: NOT KEPT: data/displays.txt: READ-ONLY DEVICE");
    assert_eq!(place_line(&hdmi), "place HDMI-A-1 left-of DP-2 end");
    assert_eq!(refused("BadName"), "SCREEN: THE COMPOSITOR REFUSED THE PLACE: A SCREEN PLACED AGAINST ITSELF, OR A NAME NOT OF 1 TO 16 LETTERS, DIGITS AND -");
    assert_eq!(refused("NoMemory"), "SCREEN: THE COMPOSITOR REFUSED THE PLACE: IT KEEPS THE PLACES OF 8 SCREENS AT MOST");
    assert_eq!(refused("Stale"), "SCREEN: THE COMPOSITOR REFUSED THE PLACE: STALE");
}

// 000-APP-0111, 177-APP-0127: the first screen's modes as the loader handed them over (handoff 46), the one in use and
// why; the mode chosen for the next start, a listed one or auto, kept in data/displays.txt as the loader reads it.
#[test]
fn the_first_screens_mode_shown_chosen_and_kept() {
    use screens::*;
    assert_eq!(parse("modes"), Ok(Asked::Modes));
    assert_eq!(parse("MODE 1024X768"), Ok(Asked::Mode(Some((1024, 768)))));
    assert_eq!(parse("mode Auto"), Ok(Asked::Mode(None)));
    for bad in ["mode", "mode 1024", "mode 0x768", "mode 1024x768 now", "mode 70000x10"] { assert_eq!(parse(bad), Err(USAGE), "{}", bad); }
    // OVMF's modes on VGA std, as words `width << 16 | height`; the loader's own choice.
    let words: Vec<u32> = [(640u32, 480u32), (800, 600), (1024, 768), (1280, 800)].iter().map(|&(w, h)| w << 16 | h).collect();
    let auto = Modes::from_words(&words, (1280, 800), 0, Choice::Auto);
    assert_eq!(modes(&auto, None), [
        "SCREEN: THE FIRST SCREEN 1280X800, THE LOADER'S OWN CHOICE (AUTO: THE MONITOR'S PREFERRED MODE, ELSE THE FIRMWARE'S)",
        "SCREEN: THE MODES THE FIRMWARE LISTS: 640X480, 800X600, 1024X768, 1280X800 (IN USE)"]);
    // A mode asked and set; another asked since for the next start; one not listed.
    let set = Modes::from_words(&words, (1024, 768), 1024 << 16 | 768, Choice::Set);
    assert_eq!(modes(&set, Some(Some((1024, 768))))[0], "SCREEN: THE FIRST SCREEN 1024X768, AS data/displays.txt ASKS");
    assert_eq!(modes(&set, Some(Some((1024, 768)))).len(), 2, "nothing else at the next start");
    assert_eq!(modes(&set, Some(None))[2], "SCREEN: AT THE NEXT START: THE LOADER'S OWN CHOICE, AS data/displays.txt NOW ASKS");
    assert_eq!(modes(&auto, Some(Some((800, 600))))[2], "SCREEN: AT THE NEXT START: 800X600, AS data/displays.txt NOW ASKS");
    let not = Modes::from_words(&words, (1280, 800), 1234 << 16 | 567, Choice::NotListed);
    assert_eq!(modes(&not, Some(Some((1234, 567))))[0], "SCREEN: THE FIRST SCREEN 1280X800, THE LOADER'S OWN CHOICE: data/displays.txt ASKS FOR 1234X567, WHICH THE FIRMWARE DOES NOT LIST");
    // Only a listed mode, or auto, is chosen.
    assert_eq!(mode_refused(&auto, Some((1024, 768))), None);
    assert_eq!(mode_refused(&auto, None), None);
    assert_eq!(mode_refused(&auto, Some((1000, 700))).as_deref(), Some("SCREEN: 1000X700 IS NOT A MODE THE FIRMWARE LISTS: 640X480, 800X600, 1024X768, 1280X800"));
    let none = Modes::from_words(&[], (800, 600), 0, Choice::Auto);
    assert_eq!(modes(&none, None)[1], "SCREEN: THE LOADER LISTED NO MODES: NONE CAN BE CHOSEN HERE");
    assert_eq!(mode_refused(&none, Some((800, 600))).as_deref(), Some("SCREEN: 800X600 CANNOT BE CHOSEN: THE LOADER LISTED NO MODES"));
    // The file: its first mode line replaced, later ones dropped, the others kept; read back as the loader reads it.
    let old = "second keep\nMODE first 800x600\nplace HDMI-A-1 right-of boot start\nmode FIRST auto\noutput second light\n";
    let new = with_mode(old, Some((1024, 768)));
    assert_eq!(new, "second keep\nmode first 1024x768\nplace HDMI-A-1 right-of boot start\noutput second light\n");
    assert_eq!((file_mode(old), file_mode(&new), file_mode("second keep\n")), (Some(None), Some(Some((1024, 768))), None), "the last line wins");
    assert_eq!(with_mode(&new, None), "second keep\nmode first auto\nplace HDMI-A-1 right-of boot start\noutput second light\n");
    assert_eq!(with_mode("", Some((640, 480))), "# The screens (177): the first screen's mode from the next start; screen mode sets it\nmode first 640x480\n");
    assert_eq!(with_mode("second keep", None), "second keep\nmode first auto\n");
    assert_eq!(mode_chosen(Some((1024, 768)), Ok(())), "SCREEN: THE FIRST SCREEN AT 1024X768 FROM THE NEXT START: KEPT IN data/displays.txt");
    assert_eq!(mode_chosen(None, Err("READ-ONLY")), "SCREEN: THE FIRST SCREEN AT THE LOADER'S OWN CHOICE (AUTO) FROM THE NEXT START: NOT KEPT: data/displays.txt: READ-ONLY");
    // Who may: a program's client is asked, the shell's own window manager not; the rest of `screen` at once.
    use clients::{for_managers, taken_by, Client, Taken};
    assert_eq!((taken_by("screen mode 1024x768", Client::Program), taken_by("screen modes", Client::Program)), (Taken::Asked, Taken::Now));
    assert_eq!(taken_by("screen mode auto", Client::Link), Taken::Now);
    assert!(for_managers("screen mode 1024x768") && for_managers(" SCREEN Mode auto "));
    for line in ["screen modes", "screen place a right-of b", "screen mode auto > ram:x", "kill 7", "screenshot", "date set 2026-12-10 12:00"] { assert!(!for_managers(line), "{}", line); }
}

#[test]
fn the_second_screens_fit_shown_set_and_kept() {
    use screens::*;
    // 213-APP-0158: `screen second` shows it (`screen` the desk too); `screen second keep|stretch` sets it, in either case.
    assert_eq!((parse(""), parse("second"), parse("second stretch"), parse("SECOND Keep")), (Ok(Asked::Desk), Ok(Asked::Show), Ok(Asked::Fit(Fit::Stretch)), Ok(Asked::Fit(Fit::Keep))));
    assert_eq!((parse("second wide"), parse("first keep"), parse("second keep now")), (Err(USAGE), Err(USAGE), Err(USAGE)));
    // The file: read back as written; the last `second` line counts; a line it does not know is left alone.
    assert_eq!((read(&text(Fit::Stretch)), read(&text(Fit::Keep))), (Some(Fit::Stretch), Some(Fit::Keep)));
    assert_eq!(read("# layout\nsecond keep\nright of first\nsecond stretch\n"), Some(Fit::Stretch));
    assert_eq!((read(""), read("second wide\n")), (None, None));
    assert!(text(Fit::Keep).starts_with('#') && text(Fit::Keep).ends_with("second keep\n"));
    // A choice keeps every other line of the file (DRV's report of 2026-11-22: the layout's, 213-DRV-0099's).
    let others = "# the screens\noutput second light\nsecond keep\nright of first\n";
    assert_eq!(updated(others, Fit::Stretch), "# the screens\noutput second light\nsecond stretch\nright of first\n");
    assert_eq!(updated("output second off\n", Fit::Keep), "output second off\nsecond keep\n", "added when none was there");
    assert_eq!(updated("second keep\nsecond stretch\n", Fit::Keep), "second keep\n", "one line left");
    assert_eq!(updated("second extend\nsecond keep # mine\n", Fit::Stretch), "second extend\nsecond stretch\n", "a second line it does not read kept");
    assert_eq!((updated("", Fit::Stretch), updated("  \n", Fit::Keep)), (text(Fit::Stretch), text(Fit::Keep)));
    assert_eq!(read(&updated(others, Fit::Stretch)), Some(Fit::Stretch));
    // Its words.
    assert_eq!(second(None), "SCREEN: NO SECOND SCREEN: NO DISPLAY DRIVER OFFERS ONE");
    assert_eq!(second(Some((1920, 1080, Fit::Keep, 1728, 1080))), "SCREEN: THE SECOND SCREEN 1920X1080, KEEP: THE FIRST SHOWN IN ITS OWN SHAPE AT 1728X1080, CENTRED");
    assert_eq!(second(Some((1920, 1080, Fit::Stretch, 1920, 1080))), "SCREEN: THE SECOND SCREEN 1920X1080, STRETCH: THE FIRST FILLS IT");
    assert_eq!(chosen(Fit::Stretch, Ok(())), "SCREEN: THE SECOND SCREEN SHOWS THE FIRST FILLING IT (SECOND STRETCH), KEPT IN data/displays.txt");
    assert_eq!(chosen(Fit::Keep, Err("READ-ONLY DEVICE")), "SCREEN: THE SECOND SCREEN SHOWS THE FIRST IN ITS OWN SHAPE (SECOND KEEP), NOT KEPT: data/displays.txt: READ-ONLY DEVICE");
}

// 205-APP-0182: a script's command waits for a program it started, never for wm already in front or a console program
// already running, so a built-in run through the Link with wm in front answers at once.
#[test]
fn a_scripts_command_waits_only_for_what_it_started() {
    use waits::started;
    let wm = Some(75);
    // a built-in with wm in front: nothing of its own
    assert_eq!(started(wm, wm), None);
    // a built-in with nothing in front, and with a console program already running
    assert_eq!(started(None, None), None);
    assert_eq!(started(Some(40), Some(40)), None);
    // a program the command started in front of wm, and one with nothing in front: its own
    assert_eq!(started(wm, Some(81)), Some(81));
    assert_eq!(started(None, Some(81)), Some(81));
    // a console program started while none ran
    assert_eq!(started(None, Some(82)), Some(82));
    // wm left the front during the command: nothing to wait for, and wm is not taken for the command's program
    assert_eq!(started(wm, None), None);
    // the next call starts from what holds the front then, not from the call before
    let mut front = wm;
    for (now, own) in [(wm, None), (Some(90), Some(90)), (Some(90), None), (None, None)] {
        assert_eq!(started(front, now), own);
        front = now;
    }
}

// A program asking for a file is lent the directory named as itself, with or without `/`, and a file or a name not
// there yet its directory: never the parent of a directory named (260-APP-0185).
#[test]
fn a_directory_named_is_lent_as_itself_and_a_file_its_directory() {
    use scope::lent_dir;
    let dirs = ["proj", "proj/sub", "docs"];
    fn lent<'a>(rest: &'a str, dirs: &[&str]) -> &'a str { lent_dir(rest, |name| dirs.contains(&name)) }
    for (rest, want) in [("proj", "proj"), ("proj/", "proj"), ("proj/sub", "proj/sub"), ("proj/sub//", "proj/sub"), ("proj/notes.txt", "proj"),
                         ("proj/sub/a.txt", "proj/sub"), ("notes.txt", ""), ("proj/new.txt", "proj"), ("gone/", "gone"), ("", "")] {
        assert_eq!(lent(rest, &dirs), want, "{rest:?}");
    }
    let mut asked = Vec::new();
    lent_dir("proj/a.txt", |name| { asked.push(String::from(name)); false });
    lent_dir("gone/", |name| { asked.push(String::from(name)); false });
    assert_eq!(asked, ["proj/a.txt"], "a name ending in / is a directory without asking");
}

// The arguments the program gets name the directory lent by the rule agent, edit, fsstep, download and effector share:
// the first argument's directory, the argument itself when it ends in `/` (260-APP-0185, as round 237's agent suite
// found when `agent data/proj` was lent data/proj and took data as its root).
#[test]
fn a_directory_lent_as_itself_reaches_the_program_with_a_slash() {
    use scope::{lent_dir, passed};
    let dirs = ["proj", "proj/sub", "data/proj"];
    // The programs' own rule: the volume, and the path up to its last `/`, which `mind::fs::use_scope` trims of `/`.
    fn root(args: &str) -> String {
        let first = args.split_whitespace().next().unwrap_or("");
        let (volume, rest) = first.split_once(':').map_or(("", first), |(v, r)| (v, r));
        let parent = rest.rfind('/').map_or("", |i| rest[..i].trim_end_matches('/'));
        if volume.is_empty() { String::from(parent) } else { format!("{volume}:{parent}") }
    }
    for (args, want, lent) in [
        ("data/proj", "data/proj/", "data/proj"),
        ("data/proj --resume", "data/proj/ --resume", "data/proj"),
        ("  proj/sub  -p x", "  proj/sub/  -p x", "proj/sub"),
        ("ram:proj --read-only", "ram:proj/ --read-only", "ram:proj"),
        ("proj/", "proj/", "proj"),
        ("proj//", "proj//", "proj"),
        ("proj/notes.txt 3", "proj/notes.txt 3", "proj"),
        ("notes.txt", "notes.txt", ""),
        ("gone/", "gone/", "gone"),
        ("ram:", "ram:", "ram:"),
        ("", "", ""),
    ] {
        let first = args.split_whitespace().next().unwrap_or("");
        let (volume, rest) = first.split_once(':').map_or(("", first), |(v, r)| (v, r));
        let dir = lent_dir(rest, |name| dirs.contains(&name));
        let got = passed(args, rest, dir);
        assert_eq!(got.as_deref().unwrap_or(args), want, "{args:?}");
        assert_eq!(got.is_some(), want != args, "{args:?}: None when the arguments stay as typed");
        let lent_root = if volume.is_empty() { String::from(dir) } else { format!("{volume}:{dir}") };
        assert_eq!(lent_root, lent, "{args:?}");
        if !first.is_empty() && first != "ram:" { assert_eq!(root(want), lent, "{args:?}: the program's root is the one lent"); }
    }
}

// 750-APP-0187: `effector status` says where the gateway keeps its state, volatile on a live boot, and the agent's by the
// same rule; without a mode, that the gateway does not run.
#[test]
fn effector_status_says_where_the_state_is_kept() {
    use effstatus::{lines, Gateway};
    let live = lines(Gateway::Runs { volatile: true, directory: "ram:system/effector_gw" }, Some((true, false)));
    assert_eq!(live, [
        "EFFECTOR: THE GATEWAY RUNS; ITS POLICY IS LOADED; NO ACTION RUNS",
        "STATE: VOLATILE IN ram:system/effector_gw (GONE AT THE NEXT BOOT)",
        "THE AGENT'S STATE: ram:system/effector, BY THE SAME RULE",
    ]);
    let disk = lines(Gateway::Runs { volatile: false, directory: "system/effector_gw" }, Some((false, true)));
    assert_eq!(disk, [
        "EFFECTOR: THE GATEWAY RUNS; NO POLICY IS LOADED, SO IT DENIES EVERYTHING; AN ACTION RUNS",
        "STATE: KEPT IN system/effector_gw",
        "THE AGENT'S STATE: system/effector, BY THE SAME RULE",
    ]);
    // No status answer, and a directory of another name: no agent's line is made up.
    assert_eq!(lines(Gateway::Runs { volatile: false, directory: "system/elsewhere" }, None), ["EFFECTOR: THE GATEWAY RUNS", "STATE: KEPT IN system/elsewhere"]);
    assert!(lines(Gateway::NotRunning, None)[0].contains("THE GATEWAY DOES NOT RUN"));
    assert_eq!(lines(Gateway::NoClient, None), ["EFFECTOR: THE SHELL HOLDS NO CLIENT OF THE GATEWAY"]);
    assert_eq!(lines(Gateway::NoAnswer, None).len(), 1);
    assert!(policyedit::USAGE.starts_with("USAGE: EFFECTOR POLICY") && policyedit::USAGE.ends_with("| EFFECTOR STATUS"));
}

// The proxy-only mode as `netpolicy` says it and wm's network page shows it (104000-APP-0183), by the broker's rule.
#[test]
fn netpolicy_says_the_proxy_only_mode_by_the_brokers_rule() {
    // The broker's rule, as the shell applies it to the lines it pages: comments left out, the first well-formed line.
    let mode = |text: &'static str| {
        let (mode, more) = netmode::mode_of(text.lines().map(|l| l.split('#').next().unwrap_or("").trim()));
        (mode.map(|m| (m.proxy, m.port)), more)
    };
    assert_eq!(mode("pxy 10.0.0.1 tcp 80\n"), (None, 0));
    assert_eq!(mode("# proxy-only pxy tcp 7300\nproxy-only pxy tcp 7300\n"), (Some(("pxy", 7300)), 0));
    assert_eq!(mode("proxy-only pxy tcp 0\nproxy-only pxy tcp 7300\nPROXY-ONLY other tcp 9\n"), (Some(("pxy", 7300)), 2));

    let on = proxymode::summary(Some(("pxy", 7300)));
    assert_eq!(on, "PROXY-ONLY MODE: ON, THROUGH pxy ON 127.0.0.1:7300; ONLY pxy AND effector REACH PAST LOOPBACK");
    assert_eq!(proxymode::summary(None), "PROXY-ONLY MODE: OFF");
    assert_eq!(proxymode::left_out(0), None);
    assert!(proxymode::left_out(2).unwrap().starts_with("PROXY-ONLY MODE: 2 OTHER PROXY-ONLY LINE(S) LEFT OUT"));
    // wm reads back what the shell said, and nothing else.
    assert_eq!(proxymode::parse(&on), Some(Some(("pxy".to_string(), 7300))));
    assert_eq!(proxymode::parse("  PROXY-ONLY MODE: OFF \r"), Some(None));
    for other in [proxymode::left_out(1).unwrap().as_str(), "PROXY-ONLY MODE: ON, THROUGH pxy ON 127.0.0.1:0; X", "pxy 10.0.0.1 tcp 80", ""] {
        assert_eq!(proxymode::parse(other), None, "{other:?}");
    }
    assert_eq!(proxymode::page_line(Some(&on)), "Proxy-only mode: on, through pxy on 127.0.0.1:7300");
    assert_eq!(proxymode::page_line(Some("PROXY-ONLY MODE: OFF")), "Proxy-only mode: off");
    assert_eq!(proxymode::page_line(None), "Proxy-only mode: not read (the shell's netpolicy shows it)");

    // The note before the question: the line as the broker reads it, against the mode in force and its line.
    let note = |adding: bool, line: &str, mode: Option<((&str, u16), &str)>| {
        proxymode::change_note(adding, line, netmode::names_the_mode(line), netmode::proxy_only_line(line), mode)
    };
    let held = Some((("pxy", 7300), "proxy-only pxy tcp 7300"));
    assert_eq!(note(true, "pxy 10.0.0.1 tcp 80", None), None);
    assert_eq!(note(false, "pxy 10.0.0.1 tcp 80", held), None);
    assert!(note(true, "proxy-only pxy tcp 0", None).unwrap().starts_with("NOT A PROXY-ONLY LINE THE BROKER TAKES"));
    assert!(note(true, "proxy-only pxy tcp 7300", None).unwrap().starts_with("THIS TURNS THE PROXY-ONLY MODE ON: EVERY PROGRAM BUT pxy AND effector"));
    assert!(note(true, "proxy-only other tcp 9", held).unwrap().ends_with("ALREADY: THE BROKER REFUSES A SECOND LINE"));
    assert!(note(false, "proxy-only  pxy tcp 7300  # the proxy", held).unwrap().starts_with("THIS TURNS THE PROXY-ONLY MODE OFF"));
    // The broker removes by words with their letter case, so another spelling of the line leaves the mode on.
    for other in ["PROXY-ONLY pxy tcp 7300", "proxy-only pxy tcp 7301", "proxy-only pxy tcp 0"] {
        assert!(note(false, other, held).unwrap().starts_with("NOT THE LINE THE PROXY-ONLY MODE IS ON BY"), "{other}");
    }
    assert!(note(false, "proxy-only pxy tcp 7300", None).unwrap().starts_with("NOT THE LINE THE PROXY-ONLY MODE IS ON BY"));
}

// The phone's own way of turning off (100005-APP-0210): the route by the word init gave, and what each answer says.
#[test]
fn the_phone_is_turned_off_by_init_and_nothing_follows_a_refusal() {
    use off::{Answer, Route};
    assert_eq!(off::route("frost-pm6125", true), Route::Init);
    assert_eq!(off::route("console frost-pm6125 x", true), Route::Init);
    assert_eq!(off::route("frost-pm6125", false), Route::Shell, "a restart is the shell's");
    for args in ["", "frost", "frost-pm6125x", "FROST-PM6125"] { assert_eq!(off::route(args, true), Route::Shell, "{args:?}"); }
    // init waits 6 s for the PMIC, so its refusal comes before the shell gives up.
    assert!(off::WAIT_MS > 6000);
    for force in [false, true] {
        for answer in [Answer::Going, Answer::Denied, Answer::Refused, Answer::Unknown] {
            let line = off::said(answer, force);
            // Only a refusal says that the phone was not turned off, and only a lost answer that it is not known.
            assert_eq!(line.starts_with("NOT TURNED OFF: "), matches!(answer, Answer::Denied | Answer::Refused), "{line}");
            assert_eq!(line.contains("NOT KNOWN"), answer == Answer::Unknown, "{line}");
        }
    }
    assert!(off::said(Answer::Going, false).contains("THE SERVICES STOP") && off::said(Answer::Going, true).contains("NOT STOPPED"));
}
