//! Host tests of the system monitors (monitor/src): CPU use from deltas, sorting, the spawn tree, the physical map,
//! graphs and the hardware report, against a fake sysmon; every tool is drawn on small and large grids.
#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../monitor/src/model.rs"]
mod model;
#[path = "../monitor/src/text.rs"]
mod text;
#[path = "../monitor/src/touch.rs"]
mod touch;
#[path = "../monitor/src/top.rs"]
mod top;
#[path = "../monitor/src/memmap.rs"]
mod memmap;
#[path = "../monitor/src/load.rs"]
mod load;
#[path = "../monitor/src/hw.rs"]
mod hw;
#[path = "../monitor/src/ipc.rs"]
mod ipc;
#[path = "../monitor/src/caps.rs"]
mod caps;

use abi::*;
use keys::{event, Key};
use model::*;
use tui::{Cell, Grid, DARK};

const MS: u64 = 1_000_000;

// A sample's busy shares of CPUs 0.. as sysmon keeps them.
fn busy(values: &[u16]) -> [u16; CPUS_KEPT] { let mut busy = [0; CPUS_KEPT]; busy[..values.len()].copy_from_slice(values); busy }

// `n` online CPUs, each with `busy` and `idle` ns so far.
fn cpus(n: u32, busy: impl Fn(u32) -> u64, idle: impl Fn(u32) -> u64) -> Vec<Cpu> {
    (0..n).map(|i| Cpu { apic: i, online: true, busy_ns: busy(i), idle_ns: idle(i), ..Cpu::default() }).collect()
}

fn task(pid: u64, parent: u64, name: &str, service: bool) -> Task {
    Task { pid, parent, name: name.into(), state: WAIT_RECEIVE, flags: if service { TASK_SERVICE } else { 0 }, caps: 3, quota_endpoints: 4, kernel: 40 << 10, ..Task::default() }
}

#[derive(Default)]
struct Fake { tasks: Vec<Task>, now: u64, ranges: Vec<Range>, samples: Vec<Sample>, slow_requested: Vec<(bool, u16)>, vmap_requests: Vec<u64>, devices: Vec<Device>, irqs: Vec<Irq>,
              lifecycle: bool, stopped: Vec<u64>, restarted: Vec<String>, endpoints: Vec<EndpointInfo>, holder_requests: Vec<u32>,
              /// sysmon's authority answer: None stands for a client without the authority badge.
              authority: Option<Vec<AuthorityEntry>>,
              /// The CPUs; none: four, two of them online.
              cpus: Vec<Cpu> }

impl Source for Fake {
    fn tasks(&mut self) -> Result<Vec<Task>, Problem> { Ok(self.tasks.clone()) }
    fn cpus(&mut self) -> Result<Vec<Cpu>, Problem> {
        if !self.cpus.is_empty() { return Ok(self.cpus.clone()); }
        Ok((0..4).map(|i| Cpu { apic: i, online: i < 2, ..Cpu::default() }).collect())
    }
    fn memory(&mut self) -> Result<Memory, Problem> {
        Ok(Memory { arena: 64 << 20, used: 16 << 20, free: 48 << 20, images: 1 << 20, screens: 8 << 20, heaps: 4 << 20, objects_limit: 16 << 20, dma_limit: 8 << 20,
                    tasks: self.tasks.len() as u32, endpoints: 8, largest_free: 40 << 20, page_tables: 1 << 20, shared: 2 << 20, tasks_limit: 65535, endpoints_limit: 65535,
                    frames: 7768 << 20, frames_free: 7679 << 20, ..Memory::default() })
    }
    fn physmap(&mut self) -> Result<Vec<Range>, Problem> { Ok(self.ranges.clone()) }
    fn endpoints(&mut self) -> Result<Vec<EndpointInfo>, Problem> { Ok(self.endpoints.clone()) }
    fn holders(&mut self, index: u32) -> Result<Vec<Holder>, Problem> {
        self.holder_requests.push(index);
        Ok(vec![Holder { pid: 5, slot: 1, rights: (CAP_READ | CAP_WRITE | CAP_GRANT) as u32, badge: 0 }, Holder { pid: 7, slot: 5, rights: (CAP_WRITE | CAP_GRANT) as u32, badge: 2 }])
    }
    fn vmap(&mut self, pid: u64) -> Result<Vec<Region>, Problem> {
        self.vmap_requests.push(pid);
        Ok(vec![Region { start: 0x80_0000_0000, bytes: 8192, kind: REGION_IMAGE, flags: REGION_READ | REGION_EXECUTE }, Region { start: 0x80_0100_0000, bytes: 4096, kind: REGION_GUARD, flags: 0 },
                Region { start: 0x80_0100_1000, bytes: 65536, kind: REGION_STACK, flags: REGION_READ | REGION_WRITE },
                Region { start: 0x80_0400_0000, bytes: 4096, kind: REGION_INFO, flags: REGION_READ }])
    }
    fn caps(&mut self, _pid: u64) -> Result<Vec<Capability>, Problem> {
        Ok(vec![Capability { slot: 2, kind: CAP_KIND_ENDPOINT as u32, endpoint: 6, ..Capability::default() }, Capability { slot: 12, kind: CAP_KIND_MEMORY as u32, ..Capability::default() }])
    }
    fn irqs(&mut self) -> Result<Vec<Irq>, Problem> { Ok(self.irqs.clone()) }
    fn devices(&mut self) -> Result<Vec<Device>, Problem> { Ok(self.devices.clone()) }
    fn history(&mut self, slow: bool, count: u16) -> Result<Vec<Sample>, Problem> {
        self.slow_requested.push((slow, count));
        Ok(self.samples.iter().rev().take(count as usize).rev().copied().collect())
    }
    fn load(&mut self) -> Result<Load, Problem> { Ok(Load { one: 12, five: 8, fifteen: 1, uptime_ms: 3_723_000, fast_ms: 100, slow_ms: 1000, ..Load::default() }) }
    fn authority(&mut self) -> Result<Vec<AuthorityEntry>, Problem> { self.authority.clone().ok_or(Problem::Denied) }
    fn now_ns(&self) -> u64 { self.now }
    fn stop(&mut self, task: &Task) -> Result<(), String> {
        if !self.lifecycle { return Err(String::from(NO_LIFECYCLE)); }
        if task.name == "init" { return Err(String::from("init and the shell cannot be stopped")); }
        self.stopped.push(task.pid);
        self.tasks.retain(|t| t.pid != task.pid);
        Ok(())
    }
    fn restart(&mut self, name: &str) -> Result<u64, String> {
        if !self.lifecycle { return Err(String::from(NO_LIFECYCLE)); }
        self.restarted.push(name.into());
        Ok(99)
    }
}

fn system() -> Fake {
    let mut tasks = vec![task(1, 0, "init", true), task(5, 1, "loader", true), task(7, 1, "shell", true), task(12, 5, "busy", false), task(13, 5, "top", false)];
    for t in &mut tasks { t.started_ns = 0; }
    Fake { tasks, now: 1000 * MS, ..Fake::default() }
}

fn chr(ch: char) -> Key { Key(event(0, ch as u32, 0)) }
fn code(code: u16) -> Key { Key(event(code, 0, 0)) }

use std::collections::BTreeSet;

fn draw(tool: &mut dyn Tool, cols: usize, rows: usize) -> Vec<String> {
    let mut cells = vec![Cell::BLANK; cols * rows];
    let mut grid = Grid::new(&mut cells, cols, rows);
    tool.draw(&mut grid, &DARK);
    (0..rows).map(|y| (0..cols).map(|x| grid.get(x, y).ch).collect()).collect()
}

#[test]
fn numbers() {
    assert_eq!(text::size(0), "0B");
    assert_eq!(text::size(1536), "1.5K");
    assert_eq!(text::size(64 << 20), "64.0M");
    assert_eq!(text::size(1500 << 20), "1.4G");
    assert_eq!(text::size(355 << 20), "355M");
    assert_eq!(text::count(1_234_567), "1 234 567");
    assert_eq!(text::count(999), "999");
    assert_eq!(text::cpu_time(83_456 * MS), "1:23.45");
    assert_eq!(text::cpu_time(3_723_000 * MS), "1:02:03");
    assert_eq!(text::uptime(3_723_000), "1:02:03");
    assert_eq!(text::uptime(90_061_000), "1d 1:01:01");
    assert_eq!(text::hundredths(7), "0.07");
    assert_eq!(text::permille(425), "42.5");
    assert_eq!([0, 3, 11, 2360, 54_880].map(text::nice_max), [1, 5, 20, 5000, 100_000]);
    assert_eq!(text::rights(REGION_READ | REGION_EXECUTE), "r-x");
}

#[test]
fn cpu_use_comes_from_run_time_deltas() {
    let mut source = system();
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    // First sight: measured since start (busy ran 600 ms of its first second).
    source.tasks[3].run_ns = 0;
    source.tasks[3].run_ns = 600 * MS;
    source.tasks[3].calls = 10;
    top.update(source.tasks.clone(), source.now);
    // One second later busy ran 500 ms more and made 100 syscalls; a newcomer ran 100 ms of its 200.
    source.now += 1000 * MS;
    source.tasks[3].run_ns += 500 * MS;
    source.tasks[3].calls += 100;
    let mut fresh = task(14, 5, "new", false);
    fresh.started_ns = source.now - 200 * MS;
    fresh.run_ns = 100 * MS;
    source.tasks.push(fresh);
    top.update(source.tasks.clone(), source.now);
    assert_eq!(top.usage_of(12).cpu, 500);
    assert_eq!(top.usage_of(12).syscalls, 100);
    assert_eq!(top.usage_of(14).cpu, 500);
    assert_eq!(top.usage_of(1).cpu, 0);
    // A counter that went backwards (a reused PID) is measured since start, never negative.
    source.tasks[3].run_ns = 10 * MS;
    source.now += 1000 * MS;
    top.update(source.tasks.clone(), source.now);
    assert!(top.usage_of(12).cpu <= 1000);
}

#[test]
fn per_cpu_load_and_rates() {
    let mut source = system();
    source.samples = (0..10).map(|i| Sample { messages: 3, syscalls: 50 + i, interrupts: 10, switches: 20, ..Sample::default() }).collect();
    source.cpus = vec![Cpu { busy_ns: 1000, online: true, ..Cpu::default() }, Cpu { apic: 1, busy_ns: 200, idle_ns: 800, online: true, ..Cpu::default() },
                       Cpu { apic: 2, busy_ns: 5000, ..Cpu::default() }];
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    assert_eq!(source.slow_requested.last(), Some(&(false, 10)), "a 1 s interval reads ten 100 ms samples");
    assert_eq!(top.busy, vec![1000, 200], "two CPUs online, since boot at first");
    source.cpus[0].busy_ns += 500; source.cpus[0].idle_ns += 500; source.cpus[1].idle_ns += 1000;
    top.refresh(&mut source).unwrap();
    assert_eq!(top.busy, vec![500, 0], "then since the last refresh");
    assert_eq!(top.rates.messages, 30);
    assert_eq!(top.rates.syscalls, 545);
    assert_eq!(top.rates.interrupts, 100);
}

#[test]
fn sorting_filter_and_tree_keep_the_selection() {
    let mut source = system();
    let mut top = top::Top::new();
    source.tasks[2].run_ns = 300 * MS; // shell
    source.tasks[3].run_ns = 900 * MS; // busy
    source.tasks[4].heap = 8 << 20; // top
    top.refresh(&mut source).unwrap();
    let pids = |top: &top::Top| top.rows().iter().map(|r| r.0.pid).collect::<Vec<_>>();
    assert_eq!(pids(&top), [12, 7, 1, 5, 13], "by CPU, then PID");
    assert_eq!(top.selected_pid(), Some(12));
    let _ = draw(&mut top, 100, 30);
    assert_eq!(top.key(chr('M'), &mut source), Flow::Redraw);
    assert_eq!(pids(&top)[0], 13, "by memory");
    assert_eq!(top.selected_pid(), Some(12), "the selection stays on the task");
    assert_eq!(top.rows()[top.list.selected].0.pid, 12);
    top.key(chr('N'), &mut source);
    assert_eq!(pids(&top), [1, 5, 7, 12, 13]);
    top.key(chr('T'), &mut source);
    assert_eq!(pids(&top)[0], 12, "by CPU time");
    // Russian layout: the key of S hides services.
    top.key(chr('ы'), &mut source);
    assert_eq!(pids(&top), [12, 13]);
    top.key(chr('s'), &mut source);
    top.key(chr('N'), &mut source);
    top.key(chr('t'), &mut source);
    let tree: Vec<(u64, usize)> = top.rows().iter().map(|r| (r.0.pid, r.1)).collect();
    assert_eq!(tree, [(1, 0), (5, 1), (12, 2), (13, 2), (7, 1)]);
    let screen = draw(&mut top, 100, 30);
    assert!(screen.iter().any(|l| l.contains("  └ busy")), "{:#?}", screen);
    assert!(top.status().contains("TREE=1"), "{}", top.status());
    // The machine's memory first, the frame pool the programs use; then the kernel's arena (211-APP-0057).
    let mem = screen.iter().position(|l| l.starts_with(" Mem  [")).expect("the memory line");
    assert!(screen[mem].contains("89.0M/7.5G used, 7.4G free"), "{}", screen[mem]);
    assert!(screen[mem + 1].starts_with(" Kern [") && screen[mem + 1].contains("kernel arena 16.0M/64.0M used, largest free 40.0M"), "{}", screen[mem + 1]);
}

#[test]
fn details_window_and_keys() {
    let mut source = system();
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    let _ = draw(&mut top, 100, 30);
    top.key(chr('N'), &mut source);
    top.key(code(KEY_DOWN), &mut source);
    assert_eq!(top.selected_pid(), Some(5));
    assert_eq!(top.key(code(KEY_ENTER), &mut source), Flow::Redraw);
    assert_eq!(source.vmap_requests, [5]);
    let details = top.details.as_ref().unwrap();
    let lines = top::Top::details_lines(details, source.now);
    assert!(lines[0].contains("PID 5  loader  service"), "{:?}", lines);
    assert!(lines[1].contains("Parent 1 init"), "{:?}", lines);
    assert!(lines.iter().any(|l| l == "Capabilities 3/4095: endpoint 1, memory 1"), "the table grows to 4095 slots (issue 171): {:?}", lines);
    assert!(lines.iter().any(|l| l.contains("4 regions, 76.0K mapped")), "the guard page is not mapped: {:?}", lines);
    assert!(lines.iter().any(|l| l == "Endpoints (slot→index): 2→6"), "{:?}", lines);
    assert!(lines.iter().any(|l| l.ends_with(", kernel 40.0K")), "{:?}", lines);
    assert!(lines.iter().any(|l| l == "CPU budget: no limit; band system"), "{:?}", lines);
    let screen = draw(&mut top, 100, 30);
    assert!(screen.iter().any(|l| l.contains("Task 5")), "{:#?}", screen);
    assert_eq!(top.key(chr('x'), &mut source), Flow::Ignored, "other keys wait while the window is open");
    assert_eq!(top.key(code(KEY_ESC), &mut source), Flow::Redraw);
    assert!(top.details.is_none());
    top.key(chr('k'), &mut source);
    assert!(top.status().ends_with("CONFIRM=STOP"));
    top.key(code(KEY_ESC), &mut source);
    assert_eq!(top.key(chr('+'), &mut source), Flow::Redraw);
    assert_eq!(top.interval_ms(), 2000);
    top.key(chr('-'), &mut source);
    top.key(chr('-'), &mut source);
    top.key(chr('-'), &mut source);
    assert_eq!(top.interval_ms(), 500);
    assert_eq!(top.key(chr('q'), &mut source), Flow::Quit);
    assert_eq!(top.key(code(KEY_ESC), &mut source), Flow::Quit);
}

#[test]
fn stop_and_restart_through_init() {
    let mut source = system();
    source.lifecycle = true;
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    let _ = draw(&mut top, 100, 30);
    top.key(chr('N'), &mut source);
    top.key(code(KEY_END), &mut source);
    top.key(code(KEY_UP), &mut source);
    assert_eq!(top.selected_pid(), Some(12));
    // r is for services; k asks first, and Cancel is the default.
    top.key(chr('r'), &mut source);
    assert!(top.notice.as_deref().unwrap().starts_with("Only boot services restart"));
    top.key(chr('k'), &mut source);
    assert!(top.status().ends_with("CONFIRM=STOP"), "{}", top.status());
    let screen = draw(&mut top, 100, 30);
    assert!(screen.iter().any(|l| l.contains("Stop busy (PID 12)?")) && screen.iter().any(|l| l.contains("[ Cancel ]")), "{:#?}", screen);
    top.key(code(KEY_ENTER), &mut source);
    assert!(source.stopped.is_empty() && top.confirm.is_none());
    top.key(chr('k'), &mut source);
    top.key(code(KEY_LEFT), &mut source);
    assert_eq!(top.key(code(KEY_ENTER), &mut source), Flow::Refresh);
    assert_eq!(source.stopped, [12]);
    assert_eq!(top.notice.as_deref(), Some("busy (PID 12) stopped"));
    top.refresh(&mut source).unwrap();
    assert!(top.tasks.iter().all(|t| t.pid != 12));
    // A service restarts.
    top.key(code(KEY_HOME), &mut source);
    top.key(code(KEY_DOWN), &mut source);
    assert_eq!(top.selected_pid(), Some(5));
    top.key(chr('r'), &mut source);
    assert!(top.status().ends_with("CONFIRM=RESTART"));
    let screen = draw(&mut top, 100, 30);
    assert!(screen.iter().any(|l| l.contains("Restart loader (PID 5)?")), "{:#?}", screen);
    top.key(code(KEY_LEFT), &mut source);
    top.key(code(KEY_ENTER), &mut source);
    assert_eq!(source.restarted, ["loader"]);
    assert_eq!(top.notice.as_deref(), Some("loader restarted as PID 99"));
    // init refuses; without a lifecycle client the reason is shown.
    top.key(code(KEY_HOME), &mut source);
    top.key(chr('k'), &mut source);
    top.key(code(KEY_LEFT), &mut source);
    top.key(code(KEY_ENTER), &mut source);
    assert_eq!(top.notice.as_deref(), Some("Stop init: init and the shell cannot be stopped"));
    source.lifecycle = false;
    top.key(code(KEY_DOWN), &mut source);
    top.key(chr('k'), &mut source);
    top.key(code(KEY_LEFT), &mut source);
    top.key(code(KEY_ENTER), &mut source);
    assert!(top.notice.as_deref().unwrap().ends_with(NO_LIFECYCLE), "{:?}", top.notice);
}

#[test]
fn columns_fit_the_screen() {
    for width in [40, 60, 79, 100, 159] {
        let columns = top::Top::columns(width, "%CPU");
        let used: usize = columns.iter().map(|c| c.1 + 1).sum();
        assert!(used <= width || columns.len() <= 5, "{} {:?}", width, columns);
        for name in ["PID", "NAME", "%CPU"] { assert!(columns.iter().any(|c| c.0 == name), "{} lacks {}", width, name); }
    }
    assert_eq!(top::Top::columns(159, "%CPU").len(), 14);
}

#[test]
fn cpu_budgets() {
    // The budget `budget` in the shell sets (scheduling contexts, C7): in the table and in a task's details.
    assert_eq!(text::budget(0, 0, false), "-");
    assert_eq!(text::budget(20_000_000, 100_000_000, false), "20/100");
    assert_eq!(text::budget(2_500_000, 10_000_000, true), "2.5/10*", "spent: it waits for its next period");
    assert_eq!(text::budget_line(20_000_000, 100_000_000, 1, false), "CPU budget: 20 ms per 100 ms (20.0% of a CPU); band application");
    assert_eq!(text::budget_line(20_000_000, 100_000_000, 1, true), "CPU budget: 20 ms per 100 ms (20.0% of a CPU); band application; spent: waits for its next period");
    let mut source = system();
    let budgeted = source.tasks.iter_mut().find(|t| t.pid == 5).unwrap();
    (budgeted.budget_ns, budgeted.period_ns, budgeted.throttled) = (20_000_000, 100_000_000, true);
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    let screen = draw(&mut top, 159, 30);
    let header = screen.iter().find(|l| l.contains("PPID")).unwrap();
    assert!(header.trim_end().ends_with("BUDGET"), "{}", header);
    let row = screen.iter().find(|l| l.contains(" loader ")).unwrap();
    assert!(row.trim_end().ends_with("20/100*"), "{}", row);
    assert!(screen.iter().find(|l| l.contains(" init ")).unwrap().trim_end().ends_with(" -"));
}

fn physmap() -> Vec<Range> {
    vec![Range { start: 0, bytes: 0x1000, kind: 3, detail: 3 }, Range { start: 0x1000, bytes: 0x9F000, kind: 7, detail: 7 }, Range { start: 0x100000, bytes: 0x700000, kind: 7, detail: 7 },
         Range { start: 0x800000, bytes: 0x800000, kind: 7, detail: 7 }, Range { start: 0x1000000, bytes: 0x400_0000, kind: 2, detail: 2 },
         Range { start: 0x1000000, bytes: 0x400_0000, kind: PHYS_ARENA, detail: 0 }, Range { start: 0x8000_0000, bytes: 0x40_0000, kind: PHYS_FRAMEBUFFER, detail: 0 },
         Range { start: 0xFD_0000_0000, bytes: 0x3_0000_0000, kind: 0, detail: 0 }]
}

#[test]
fn physical_map() {
    let ranges = physmap();
    let merged = memmap::merge(&ranges);
    // The two touching free ranges become one; the arena follows the loader data it lies in.
    assert_eq!(merged.iter().filter(|r| r.kind == 7).count(), 2);
    assert!(merged.iter().any(|r| r.kind == 7 && r.start == 0x100000 && r.bytes == 0xF00000));
    let arena = merged.iter().position(|r| r.kind == PHYS_ARENA).unwrap();
    assert_eq!(merged[arena - 1].kind, 2);
    // 4 GiB in 64 cells of 64 MiB: the first is mostly free RAM, the arena wins over loader data, then a hole, the framebuffer.
    let bar = memmap::bar_kinds(&ranges, 4 << 30, 64);
    assert_eq!(bar[0], Some(PHYS_ARENA));
    assert_eq!(bar[1], Some(PHYS_ARENA), "the arena ends at 80 MiB");
    assert_eq!(bar[2], None);
    assert_eq!(bar[32], Some(PHYS_FRAMEBUFFER));
    let bar = memmap::bar_kinds(&ranges, 0x1000000, 16);
    assert_eq!(bar[0], Some(7));
    assert_eq!(memmap::ram(&ranges), (0x9F000 + 0xF00000 + 0x400_0000 + 0x1000, 0x9F000 + 0xF00000));
}

#[test]
fn memmap_views() {
    let mut source = system();
    source.ranges = physmap();
    let mut map = memmap::Memmap::new();
    map.refresh(&mut source).unwrap();
    let screen = draw(&mut map, 100, 30);
    assert!(screen.iter().any(|l| l.contains("RAM 79.6M usable, 15.6M free; 8 ranges")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("kernel arena")));
    assert_eq!(map.key(chr('m'), &mut source), Flow::Redraw);
    assert!(!map.merged);
    assert_eq!(map.key(chr('2'), &mut source), Flow::Redraw);
    let screen = draw(&mut map, 100, 30);
    assert!(screen.iter().any(|l| l.contains("Kernel arena 64.0M: used 16.0M (25.0%), free 48.0M, largest free block 40.0M")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("Free outside the largest block: 8.0M (fragmentation); shared memory mapped by tasks: 2.0M")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("page tables") && l.contains("1.0M")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("Tasks 5, endpoints 8")), "counts without the root quota (issue 171): {:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("screens") && l.contains("8.0M") && l.contains("12.5%")), "{:#?}", screen);
    map.key(code(KEY_TAB), &mut source);
    assert_eq!(map.view, memmap::View::Process);
    assert_eq!(source.vmap_requests, [1]);
    let _ = draw(&mut map, 100, 30);
    map.key(code(KEY_END), &mut source);
    assert_eq!(source.vmap_requests, [1, 13]);
    let screen = draw(&mut map, 100, 30);
    assert!(screen.iter().any(|l| l.contains("Address space of top (PID 13)")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("0x0000008001001000     64.0K  rw-    stack")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("0x0000008001000000      4.0K  ---    guard")), "{:#?}", screen);
    assert!(map.status().starts_with("VIEW=PROCESS PID=13"), "{}", map.status());
    map.key(chr('4'), &mut source);
    let screen = draw(&mut map, 100, 30);
    assert!(screen.iter().any(|l| l.contains("     busy")), "the quota tree indents children: {:#?}", screen);
    assert_eq!(map.key(chr('q'), &mut source), Flow::Quit);
}

#[test]
fn graphs() {
    assert_eq!(load::resample(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 5), [1, 3, 5, 7, 9]);
    assert_eq!(load::resample(&[4, 4], 10), [4, 4]);
    assert_eq!(load::resample(&[1, 2, 3], 2), [1, 2]);
    let mut source = system();
    source.samples = (0..300).map(|i| Sample { busy: busy(&[500, 1000]), busy_total: 750, interrupts: 7, used_kib: 16384, tasks: 5 + (i % 2) as u32, ..Sample::default() }).collect();
    let mut view = load::LoadView::new();
    view.refresh(&mut source).unwrap();
    assert_eq!(source.slow_requested, [(false, 300)]);
    assert_eq!(view.values(load::Series::Interrupts)[0], 70, "per second from 100 ms samples");
    assert_eq!(view.values(load::Series::CpuTotal)[0], 750);
    assert_eq!(view.series().len(), 8, "two CPUs online, six counters");
    let title = view.title(load::Series::Arena, &view.values(load::Series::Arena));
    assert_eq!(title, "kernel arena  16.0M of 64.0M  max 16.0M");
    let screen = draw(&mut view, 160, 50);
    assert!(screen.iter().any(|l| l.contains("CPU1  100.0%")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains('⣿')), "graphs drawn in braille");
    view.key(chr('c'), &mut source);
    assert_eq!(view.series()[0], load::Series::CpuTotal);
    view.key(chr('2'), &mut source);
    assert_eq!(source.slow_requested.last(), Some(&(true, 600)));
    assert!(view.status().starts_with("WINDOW=10MIN TOTAL=1"));
}

#[test]
fn task_graph_to_its_own_scale() {
    // 171-APP-0006: the task graph is scaled to its own maximum, not to the root quota the kernel reports (65 535).
    let mut source = system();
    source.samples = (0..300).map(|i| Sample { busy: busy(&[500]), tasks: if i < 150 { 20 } else { 60 }, ..Sample::default() }).collect();
    let mut view = load::LoadView::new();
    view.refresh(&mut source).unwrap();
    assert_eq!(view.title(load::Series::Tasks, &view.values(load::Series::Tasks)), "tasks  60  max 60");
    let screen = draw(&mut view, 160, 50);
    let title = screen.iter().position(|l| l.contains("tasks  60  max 60")).expect("the task graph");
    assert!(screen[title].trim_end().ends_with(" 100"), "a round top above the maximum: {:?}", screen[title]);
    // Rows of the plot with a dot at a column of the first half (20 tasks) and of the second (60 tasks).
    let plot: Vec<Vec<char>> = screen[title + 1..].iter().take_while(|l| !l.contains("max")).map(|l| l.chars().collect()).collect();
    let rows = |column: usize| plot.iter().filter(|l| l.get(column).is_some_and(|&c| ('\u{2801}'..='\u{28FF}').contains(&c))).count();
    let (low, high) = (rows(20), rows(120));
    assert!(low >= 1 && high >= 2 * low, "20 then 60 tasks: {} and {} rows of {}: {:#?}", low, high, plot.len(), screen);
}

#[test]
fn lists_page_by_page() {
    // 171-APP-0007: a list longer than a page (a task's 150 capabilities, 64 a page) is read whole; a full last page
    // takes one more call, which comes back empty.
    let items: Vec<u32> = (0..150).collect();
    let mut starts = Vec::new();
    let all = paged(64, |start| { starts.push(start); Ok(items.iter().copied().skip(start as usize).take(64).collect()) }).unwrap();
    assert_eq!((all, starts), (items.clone(), vec![0, 64, 128]));
    let mut starts = Vec::new();
    let all = paged(64, |start| { starts.push(start); Ok(items[..128].iter().copied().skip(start as usize).take(64).collect()) }).unwrap();
    assert_eq!((all.len(), starts), (128, vec![0, 64, 128]));
    assert_eq!(paged::<u32>(64, |_| Err(Problem::Busy)), Err(Problem::Busy));
}

#[test]
fn root_quota_in_the_endpoint_column() {
    // 171-APP-0006: init holds the root quota (65 535) and lends loader 65 279: their use alone fits the EP column.
    let mut source = system();
    source.tasks[0].quota_endpoints = 65535; source.tasks[0].used_endpoints = 65302;
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    let screen = draw(&mut top, 160, 30);
    let init = screen.iter().find(|l| l.contains(" init ")).unwrap();
    assert!(init.contains(" 65302 ") && !init.contains("65535"), "{:?}", init); // BUDGET comes after EP
    assert!(screen.iter().any(|l| l.contains(" busy ") && l.contains(" 0/4 ")), "{:#?}", screen);
}

#[test]
fn every_cpu() {
    // 171-APP-0007: top draws a bar for every CPU, more to a row for more CPUs, at most 8 rows; load draws a graph for
    // each of the 16 a sample keeps, and the mean and the busiest of all.
    let mut source = system();
    source.cpus = cpus(16, |i| 10 * i as u64, |i| 1000 - 10 * i as u64);
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    assert_eq!(top.busy.len(), 16);
    let screen = draw(&mut top, 100, 37);
    for cpu in 0..16 { assert!(screen.iter().any(|l| l.contains(&format!("CPU{} ", cpu))), "CPU{}: {:#?}", cpu, screen); }
    assert!(screen.iter().any(|l| l.contains("CPU15 [") && l.contains("15.0%")), "{:#?}", screen);
    let header = screen.iter().position(|l| l.contains("PID") && l.contains("NAME")).unwrap();
    assert!(header <= 2 + 8 + 3, "8 rows of two bars, the memory's two lines: {:#?}", screen);
    // 64 CPUs on 100 columns: four to a row, 8 rows; the last row sums up the CPUs that do not fit.
    source.cpus = cpus(64, |i| if i == 63 { 900 } else { 100 }, |i| if i == 63 { 100 } else { 900 });
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    let screen = draw(&mut top, 100, 37);
    assert!(screen.iter().any(|l| l.contains("CPU27 [")) && !screen.iter().any(|l| l.contains("CPU28 [")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("CPU28–63: 12.2%, the busiest CPU63 90.0%")), "{:#?}", screen);
    // load: 20 CPUs online, a sample keeps 16 one by one and every CPU in its mean and maximum.
    source.cpus = cpus(20, |_| 0, |_| 0);
    source.samples = (0..300).map(|_| Sample { busy: busy(&[100; 16]), busy_total: 150, busy_max: 900, ..Sample::default() }).collect();
    let mut view = load::LoadView::new();
    view.refresh(&mut source).unwrap();
    let series = view.series();
    assert_eq!(series[..16], (0..16).map(load::Series::Cpu).collect::<Vec<_>>()[..]);
    assert_eq!(series[16..18], [load::Series::CpuTotal, load::Series::CpuMax]);
    assert_eq!(view.title(load::Series::CpuMax, &view.values(load::Series::CpuMax)), "busiest CPU  90.0%  avg 90.0%  max 90.0%");
    assert_eq!(view.title(load::Series::CpuTotal, &view.values(load::Series::CpuTotal)), "CPU total (20)  15.0%  avg 15.0%  max 15.0%");
    let screen = draw(&mut view, 100, 37);
    assert!(screen.iter().any(|l| l.contains("CPU15  10.0%")) && screen.iter().any(|l| l.contains("busiest CPU  90.0%")), "every graph on a 100x37 screen: {:#?}", screen);
}

#[test]
fn the_hardware_report_names_aarch64s_own() {
    // 000-APP-0137: aarch64's CPU IDs are MPIDR affinities and its clock the generic timer, whose rate CNTFRQ_EL0
    // states; EL0 reads no ID registers, so no features line.
    let mut source = system();
    source.ranges = physmap();
    let (ids, counter, counter_rate) = hw::AARCH64_NAMES;
    let local = hw::Local { vendor: "AArch64".into(), tsc_hz: 62_500_000, resolution_ns: 16, width: 800, height: 600, stride: 800, ids, counter, counter_rate, ..hw::Local::default() };
    let mut report = hw::Hw::new(local);
    report.refresh(&mut source).unwrap();
    let lines: Vec<String> = report.lines().into_iter().map(|l| l.0).collect();
    let has = |text: &str| assert!(lines.iter().any(|l| l.contains(text)), "{:?} lacks {:?}", lines, text);
    has("2 CPUs online, MPIDR affinities 0, 1");
    has("generic timer 62.500 MHz (CNTFRQ_EL0), monotonic clock resolution 16 ns");
    assert!(!lines.iter().any(|l| l.contains("APIC") || l.contains("TSC")), "{:?}", lines);
    let processor = lines.iter().position(|l| l == "Processor").unwrap();
    assert_eq!(lines[processor + 3], "", "no features line: {:?}", &lines[processor..processor + 4]);
}

#[test]
fn hardware_report() {
    let mut source = system();
    source.ranges = physmap();
    source.devices = vec![Device { class: 0x010180, index: 3, holder: 5, irq: 14, bars: [0, 0, 0, 0, 16, 0], location: 1 << 3 | 1, io_bars: 1 << 4, ..Device::default() },
                          Device { class: 0x0C0330, index: 4, holder: 0, irq: 11, bars: [0x4000, 0, 0, 0, 0, 0], location: 2 << 8 | 4 << 3, ..Device::default() }];
    source.irqs = vec![Irq { line: 1, count: 1234, holder: 7, endpoint: 4, masked: false, holders: 2 }, Irq { line: 3, ..Irq::default() }];
    let (ids, counter, counter_rate) = hw::X86_NAMES;
    let local = hw::Local { vendor: "GenuineIntel".into(), brand: "Test CPU".into(), family: 6, model: 85, stepping: 4, features: vec![("NX", true), ("x2APIC", false)],
                            tsc_hz: 2_400_000_000, resolution_ns: 1, width: 1280, height: 800, stride: 1280, ids, counter, counter_rate };
    let mut report = hw::Hw::new(local);
    report.refresh(&mut source).unwrap();
    let lines: Vec<String> = report.lines().into_iter().map(|l| l.0).collect();
    let has = |text: &str| assert!(lines.iter().any(|l| l.contains(text)), "{:?} lacks {:?}", lines, text);
    has("Test CPU");
    has("GenuineIntel, family 6, model 85, stepping 4");
    has("2 CPUs online, APIC IDs 0, 1");
    has("+NX  -x2APIC");
    has("TSC 2400.000 MHz (calibrated)");
    has("GOP framebuffer 1280x800, 1280 pixels per line, 32 bits per pixel, 4.0M at 0x80000000");
    has("00:01.1  010180  IDE controller   IRQ 14  loader (PID 5)");
    has("BAR4 16B io");
    has("02:04.0  0C0330  USB xHCI");
    has("USB xHCI");
    has("IRQ 1         1 234 interrupts  shell (PID 7) (+1 holding a copy), endpoint 4");
    assert!(!lines.iter().any(|l| l.contains("IRQ 3 ")), "unused lines are left out");
    let _ = draw(&mut report, 80, 10);
    report.key(code(KEY_TAB), &mut source);
    assert!(report.top > 0);
    assert_eq!(report.key(chr('r'), &mut source), Flow::Refresh);
    assert_eq!(report.key(code(KEY_ESC), &mut source), Flow::Quit);
}

#[test]
fn every_tool_draws_on_any_screen() {
    let mut source = system();
    source.ranges = physmap();
    source.samples = vec![Sample::default(); 50];
    source.endpoints = vec![EndpointInfo { index: 3, server: 5, holders: 4, messages: 10, ..EndpointInfo::default() }];
    let mut tools: Vec<Box<dyn Tool>> = vec![Box::new(top::Top::new()), Box::new(memmap::Memmap::new()), Box::new(load::LoadView::new()), Box::new(hw::Hw::new(hw::Local::default())),
                                             Box::new(ipc::Ipc::new()), Box::new(caps::Caps::new(0))];
    source.authority = Some(authority());
    for tool in tools.iter_mut() {
        tool.refresh(&mut source).unwrap();
        for (cols, rows) in [(20, 6), (40, 12), (80, 25), (100, 37), (160, 50), (240, 67)] {
            for key in ['1', '2', '3', '4', 'c'] {
                let _ = tool.key(chr(key), &mut source);
                let _ = draw(tool.as_mut(), cols, rows);
                for code_ in [KEY_DOWN, KEY_END, KEY_PAGE_DOWN, KEY_TAB] { let _ = tool.key(code(code_), &mut source); let _ = draw(tool.as_mut(), cols, rows); }
            }
        }
    }
}

#[test]
fn ipc_wait_graph_and_deadlocks() {
    // 12 sends to endpoint 9 (served by 13), 13 waits for a reply from 12: a deadlock; 7 waits for a reply from 5.
    let mut tasks = system().tasks;
    let set = |tasks: &mut Vec<Task>, pid: u64, state: u8, wait: u64| { let t = tasks.iter_mut().find(|t| t.pid == pid).unwrap(); t.state = state; t.wait = wait; };
    set(&mut tasks, 12, WAIT_SEND, 9);
    set(&mut tasks, 13, WAIT_REPLY, 12);
    set(&mut tasks, 7, WAIT_REPLY, 5);
    let endpoints = vec![EndpointInfo { index: 9, server: 13, ..EndpointInfo::default() }, EndpointInfo { index: 4, server: 5, ..EndpointInfo::default() }];
    let edges = ipc::edges(&tasks, &endpoints);
    assert_eq!(edges.len(), 3);
    assert!(edges.contains(&ipc::Edge { from: 12, to: 13, endpoint: Some(9) }));
    assert_eq!(ipc::cycles(&edges), vec![vec![12, 13]], "one deadlock, reported once");
    // A sender to an endpoint without a server waits for nobody: no cycle through it.
    let lonely = ipc::edges(&tasks, &[]);
    assert!(lonely.contains(&ipc::Edge { from: 12, to: 0, endpoint: Some(9) }) && ipc::cycles(&lonely).is_empty());
    let mut view = ipc::Ipc::new();
    let mut source = system();
    source.tasks = tasks;
    source.endpoints = endpoints;
    view.refresh(&mut source).unwrap();
    let lines = view.wait_lines();
    assert_eq!(lines[0], "DEADLOCK: busy (PID 12) → top (PID 13) → busy (PID 12)", "{:?}", lines);
    assert!(lines.iter().any(|l| l == "shell (PID 7) waits for a reply from loader (PID 5)"), "{:?}", lines);
    assert!(view.status().contains("EDGES=3 DEADLOCKS=1"), "{}", view.status());
}

#[test]
fn ipc_endpoints_and_holders() {
    let mut source = system();
    source.endpoints = vec![EndpointInfo { index: 4, server: 5, holders: 3, senders: 1, receiving: 0, messages: 1234, busy: 2, timeouts: 1, creator: 1, ..EndpointInfo::default() },
                            EndpointInfo { index: 2, server: 7, holders: 2, receiving: 1, messages: 50000, irq: 1, creator: 1, ..EndpointInfo::default() }];
    let mut view = ipc::Ipc::new();
    view.refresh(&mut source).unwrap();
    let screen = draw(&mut view, 120, 20);
    assert!(screen.iter().any(|l| l.contains("2 endpoints, 51 234 messages, senders wait in order (ABI 3)")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("   4  loader (PID 5)               3      1     0      1 234       2         1    —  init (PID 1)")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("   2  shell (PID 7)") && l.contains("  1  init (PID 1)")), "the bound IRQ: {:#?}", screen);
    view.key(chr('m'), &mut source);
    assert!(view.status().starts_with("VIEW=ENDPOINTS SORT=MESSAGES ENDPOINTS=2 SELECTED=2"), "{}", view.status());
    assert_eq!(view.key(code(KEY_ENTER), &mut source), Flow::Redraw);
    assert_eq!(source.holder_requests, [2]);
    let screen = draw(&mut view, 120, 20);
    assert!(screen.iter().any(|l| l.contains("Endpoint 2: 2 holders")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("loader (PID 5)                1  rwg--   —")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("shell (PID 7)                 5  -wg--   0x2")), "{:#?}", screen);
    // The fifth right, b: may set a badge (ABI 6, 000-KRN-0073).
    assert_eq!(ipc::rights((CAP_READ | CAP_WRITE | CAP_GRANT | CAP_KEEP | CAP_BADGE) as u32), "rwgkb");
    assert_eq!(ipc::rights((CAP_WRITE | CAP_BADGE) as u32), "-w--b");
    assert_eq!(view.key(code(KEY_ESC), &mut source), Flow::Redraw);
    assert!(view.holders.is_none());
    view.key(chr('2'), &mut source);
    let screen = draw(&mut view, 120, 20);
    assert!(screen.iter().any(|l| l.contains("No task waits for another.")), "{:#?}", screen);
    assert_eq!(view.key(chr('q'), &mut source), Flow::Quit);
}

/// init (1) holds the originals; loader (5) and shell (7) got copies from init; the shell lent a copy of its copy to top
/// (13); busy (12) holds a memory object of its own.
fn authority() -> Vec<AuthorityEntry> {
    let endpoint = |node: u64, parent: u64, pid: u64, slot: u32, index: u32, badge: u32| AuthorityEntry { node, parent, pid, slot, kind: CAP_KIND_ENDPOINT as u32,
        rights: (CAP_READ | CAP_WRITE | CAP_GRANT) as u32, badge, endpoint: index, ..AuthorityEntry::default() };
    vec![endpoint(100, 0, 1, 3, 9, 0), endpoint(101, 100, 5, 1, 9, 0), endpoint(102, 100, 7, 10, 9, 1), endpoint(103, 102, 13, 10, 9, 1),
         endpoint(110, 0, 1, 4, 10, 0), AuthorityEntry { node: 120, parent: 0, pid: 12, slot: 16, kind: CAP_KIND_MEMORY as u32, size: 8192, ..AuthorityEntry::default() },
         // A copy whose parent is gone (the holder exited): a root of its own.
         endpoint(130, 999, 7, 11, 10, 0),
         // init keeps the process-control privilege it grants in escrow (issue 170).
         AuthorityEntry { node: 140, parent: 0, pid: 1, slot: 20, kind: CAP_KIND_ESCROW as u32, rights: CAP_KIND_CONTROL as u32, ..AuthorityEntry::default() }]
}

#[test]
fn caps_tree_and_revoke() {
    let entries = authority();
    let order: Vec<(u64, usize)> = caps::forest(&entries).iter().map(|&(i, depth)| (entries[i].node, depth)).collect();
    assert_eq!(order, [(100, 0), (101, 1), (102, 1), (103, 2), (110, 0), (140, 0), (130, 0), (120, 0)], "roots by PID and slot, children below");
    let below: Vec<u64> = caps::subtree(&entries, 100).iter().map(|&(i, _)| entries[i].node).collect();
    assert_eq!(below, [101, 102, 103], "a revoke of init's original removes every copy");
    assert!(caps::subtree(&entries, 103).is_empty());
    // A loop in a malformed table ends.
    let looped = vec![AuthorityEntry { node: 1, parent: 2, ..AuthorityEntry::default() }, AuthorityEntry { node: 2, parent: 1, ..AuthorityEntry::default() }];
    assert!(caps::forest(&looped).len() <= 2);

    let mut source = system();
    source.authority = Some(entries);
    let mut tool = caps::Caps::new(7);
    tool.refresh(&mut source).unwrap();
    assert!(tool.status().starts_with("VIEW=TASK PID=7 SLOTS=2 ENTRIES=8 ROOTS=5 SELECTED=7:10 KIND=endpoint REVOKE=- DENIED=0"), "{}", tool.status());
    let screen = draw(&mut tool, 120, 20);
    assert!(screen.iter().any(|l| l.contains("shell (PID 7): 2 capabilities")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("slot 10  endpoint rwg--  badge 0x1    EP 9") && l.contains("init (PID 1) slot 3")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("slot 11") && l.contains("kernel")), "a parent that is gone: {:#?}", screen);
    // Enter: what a revoke of the shell's copy removes (top's copy).
    assert_eq!(tool.key(code(KEY_ENTER), &mut source), Flow::Redraw);
    assert!(tool.status().contains("REVOKE=1"), "{}", tool.status());
    let screen = draw(&mut tool, 120, 20);
    assert!(screen.iter().any(|l| l.contains("Revoke slot 10 of shell")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("A revoke removes 1 capabilities:")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("top (PID 13)  slot 10")), "{:#?}", screen);
    tool.key(code(KEY_ESC), &mut source);
    assert!(tool.revoke.is_none());
    // ←/→ go through the tasks; the Tree view shows the forest.
    tool.key(code(KEY_LEFT), &mut source);
    assert!(tool.status().starts_with("VIEW=TASK PID=5 SLOTS=1"), "{}", tool.status());
    tool.key(chr('2'), &mut source);
    tool.key(code(KEY_ENTER), &mut source);
    assert!(tool.status().starts_with("VIEW=TREE") && tool.status().contains("SELECTED=1:3 KIND=endpoint REVOKE=3"), "{}", tool.status());
    tool.key(code(KEY_ESC), &mut source);
    let screen = draw(&mut tool, 120, 20);
    assert!(screen.iter().any(|l| l.contains("    top (PID 13)  slot 10")), "two levels down: {:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("busy (PID 12)  slot 16  memory") && l.contains("8.0K")), "{:#?}", screen);
    assert!(screen.iter().any(|l| l.contains("init (PID 1)  slot 20  escrow   ----") && l.contains("of control")), "a privilege in escrow: {:#?}", screen);
    assert_eq!(tool.key(chr('q'), &mut source), Flow::Quit);

    // Without the authority client: nothing but the notice.
    let mut source = system();
    let mut tool = caps::Caps::new(0);
    tool.refresh(&mut source).unwrap();
    assert!(tool.status().contains("ENTRIES=0") && tool.status().ends_with("DENIED=1"), "{}", tool.status());
    let screen = draw(&mut tool, 120, 20);
    assert!(screen.iter().any(|l| l.contains("No authority")), "{:#?}", screen);
}

#[test]
fn load_graphs_line_up() {
    // Issue u012: whatever the width of its scale label (100%, 50 000/s, 64.0M, 32), every graph starts and ends at
    // the same columns as the others in its column of graphs, and the labels end in one column.
    let mut source = system();
    source.samples = (0..300).map(|i| Sample { busy: busy(&[500, 1000]), busy_total: 750, interrupts: 5000, syscalls: 30, messages: 400, switches: 2, used_kib: 16384,
                                                tasks: 5 + (i % 2) as u32, ..Sample::default() }).collect();
    let mut view = load::LoadView::new();
    view.refresh(&mut source).unwrap();
    let braille = |c: char| ('\u{2800}'..='\u{28FF}').contains(&c);
    for (cols, rows) in [(78, 46), (80, 25), (100, 37), (158, 23), (160, 50), (240, 67)] {
        let screen = draw(&mut view, cols, rows);
        let lines: Vec<Vec<char>> = screen.iter().map(|l| l.chars().collect()).collect();
        let shown = || screen.join("\n");
        // Where the plots start (a run of braille) and end (their right border).
        let starts: BTreeSet<usize> = lines.iter().flat_map(|l| (0..l.len()).filter(|&x| braille(l[x]) && (x == 0 || !braille(l[x - 1])))).collect();
        let borders: BTreeSet<usize> = lines.iter().flat_map(|l| (0..l.len()).filter(|&x| l[x] == '│')).collect();
        assert!(!borders.is_empty() && borders.len() <= 2 && starts.len() == borders.len(), "{}x{}: starts {:?}, borders {:?}\n{}", cols, rows, starts, borders, shown());
        // A graph's scale label is on its title row, between its border's column and the next column of graphs.
        let starts: Vec<usize> = starts.into_iter().collect();
        for (n, &border) in borders.iter().enumerate() {
            let limit = starts.get(n + 1).copied().unwrap_or(cols);
            let ends: BTreeSet<usize> = (1..lines.len() - 1)
                .filter(|&y| lines[y + 1][border] == '│' && lines[y][border] != '│')
                .filter_map(|y| (border + 1..limit).rev().find(|&x| lines[y][x] != ' '))
                .collect();
            assert_eq!(ends.len(), 1, "{}x{}: the labels over the border at {} end at {:?}\n{}", cols, rows, border, ends, shown());
        }
    }
}

// A press on words of the screen, the lowest of them, and the button let go: what the press did, else what the end of it did.
fn on(tool: &mut dyn Tool, source: &mut Fake, size: (usize, usize), words: &str) -> Flow {
    let screen = draw(tool, size.0, size.1);
    let (x, y) = screen.iter().enumerate().rev().find_map(|(y, line)| line.find(words).map(|at| (line[..at].chars().count(), y))).unwrap_or_else(|| panic!("no {words}: {screen:#?}"));
    press(tool, source, x, y)
}

fn press(tool: &mut dyn Tool, source: &mut Fake, x: usize, y: usize) -> Flow {
    let down = tool.pointer(x, y, true, 0, source);
    let up = tool.pointer(x, y, false, 0, source);
    if down == Flow::Ignored { up } else { down }
}

const WIDE: (usize, usize) = (120, 30);
const PHONE: (usize, usize) = (45, 51);

#[test]
fn top_is_used_by_presses_alone() {
    // 000-APP-0305, on a desk's screen and on a phone's.
    for size in [WIDE, PHONE] {
        let mut source = system();
        source.lifecycle = true;
        let mut top = top::Top::new();
        top.refresh(&mut source).unwrap();
        // A line is gone to, then opened; a press anywhere closes the window over it.
        assert_eq!(on(&mut top, &mut source, size, "busy"), Flow::Redraw);
        assert_eq!((top.selected_pid(), top.details.is_none()), (Some(12), true));
        on(&mut top, &mut source, size, "busy");
        assert_eq!(top.details.as_ref().map(|d| d.task.pid), Some(12));
        draw(&mut top, size.0, size.1);
        assert_eq!((press(&mut top, &mut source, 1, 1), top.details.is_none()), (Flow::Redraw, true));
        // The titles sort, the words at the foot do what they say.
        for (title, sort) in [("PID", top::Sort::Pid), ("MEM", top::Sort::Memory), ("%CPU", top::Sort::Cpu), ("TIME", top::Sort::Time)] {
            // A narrow screen has not all the titles; the word at the foot goes from one to the next.
            let head = |top: &mut top::Top| draw(top, size.0, size.1).into_iter().enumerate().find(|(_, line)| line.contains("PID ")).unwrap();
            let (y, line) = head(&mut top);
            if let Some(x) = line.find(title) { press(&mut top, &mut source, x + title.len() - 1, y); }
            else { assert_eq!(size, PHONE); while top.sort != sort { on(&mut top, &mut source, size, "o sort"); } }
            assert!(head(&mut top).1.contains(title), "the column it is sorted by is there");
            assert_eq!(top.sort, sort, "{title}");
        }
        on(&mut top, &mut source, size, "t tree");
        on(&mut top, &mut source, size, "S services");
        assert_eq!((top.tree, top.hide_services, top.rows().len()), (true, true, 2));
        on(&mut top, &mut source, size, "S services");
        on(&mut top, &mut source, size, "+ slower");
        assert_eq!(top.interval_ms(), 2000);
        on(&mut top, &mut source, size, "- faster");
        on(&mut top, &mut source, size, "Enter details");
        assert!(top.details.is_some());
        draw(&mut top, size.0, size.1);
        press(&mut top, &mut source, 1, 1);
        // A program stopped: asked for, given up, asked for again. What came of it is taken away by a press.
        if top.selected_pid() != Some(12) { on(&mut top, &mut source, size, "busy"); }
        on(&mut top, &mut source, size, "k stop");
        assert!(top.confirm.is_some());
        draw(&mut top, size.0, size.1);
        assert_eq!((press(&mut top, &mut source, 0, 0), top.confirm.is_some()), (Flow::Ignored, true), "beside the buttons");
        on(&mut top, &mut source, size, "[ Cancel ]");
        assert!(top.confirm.is_none() && source.stopped.is_empty());
        on(&mut top, &mut source, size, "k stop");
        assert_eq!(on(&mut top, &mut source, size, "[ Stop ]"), Flow::Refresh);
        assert_eq!(source.stopped, [12]);
        top.refresh(&mut source).unwrap();
        on(&mut top, &mut source, size, "busy (PID 12) stopped");
        assert!(top.notice.is_none());
        assert_eq!(on(&mut top, &mut source, size, "q quit"), Flow::Quit);
    }
}

#[test]
fn lists_go_by_the_wheel_and_by_a_drag() {
    let mut source = system();
    source.tasks = (1..=60).map(|pid| task(pid, 0, &format!("task{pid:02}"), false)).collect();
    let mut top = top::Top::new();
    top.sort = top::Sort::Pid;
    top.refresh(&mut source).unwrap();
    draw(&mut top, 120, 30);
    let height = top.list().unwrap().2;
    // The wheel moves the list; the line chosen stays on the screen.
    assert_eq!(top.pointer(5, 15, false, 1, &mut source), Flow::Redraw);
    assert_eq!((top.list.top, top.list.selected, top.selected_pid()), (3, 3, Some(4)));
    // A drag upwards goes on in the list, and is no press on the line where it ends or began.
    draw(&mut top, 120, 30);
    let first = 30 - 1 - height;
    top.pointer(5, first + 10, true, 0, &mut source);
    assert_eq!(top.list.selected, 13, "the line pressed");
    for y in (first + 2..first + 10).rev() { top.pointer(5, y, true, 0, &mut source); draw(&mut top, 120, 30); }
    assert_eq!((top.pointer(5, first + 2, false, 0, &mut source), top.list.top, top.list.selected), (Flow::Ignored, 11, 13));
    assert!(top.details.is_none());
    // Past the ends it stays.
    for _ in 0..40 { top.pointer(5, 15, false, 1, &mut source); }
    assert_eq!((top.list.top, top.selected_pid()), (60 - height, Some(60 - height as u64 + 1)));
    for _ in 0..40 { top.pointer(5, 15, false, -1, &mut source); }
    assert_eq!((top.list.top, top.list.selected), (0, height - 1));
    // Tasks that come and go between the press and its end do not change what is opened.
    draw(&mut top, 120, 30);
    press(&mut top, &mut source, 5, first + 4);
    assert_eq!(top.selected_pid(), Some(5));
    draw(&mut top, 120, 30);
    top.pointer(5, first + 4, true, 0, &mut source);
    source.tasks.remove(0);
    top.refresh(&mut source).unwrap();
    draw(&mut top, 120, 30);
    top.pointer(5, first + 4, false, 0, &mut source);
    assert_eq!(top.details.as_ref().map(|d| d.task.pid), Some(5));
    // An empty list takes presses and the wheel.
    let mut empty = top::Top::new();
    draw(&mut empty, 80, 25);
    for y in 0..24 { for x in 0..60 { press(&mut empty, &mut source, x, y); } }
    empty.pointer(3, 12, false, 1, &mut source);
}

#[test]
fn the_other_monitors_are_used_by_presses() {
    for size in [WIDE, PHONE] {
        let mut source = system();
        source.ranges = (0..80).map(|i| Range { start: i * 0x20_0000, bytes: 0x10_0000, kind: 7, detail: 0 }).collect();
        source.endpoints = (0..5).map(|i| EndpointInfo { index: i, server: 5, holders: 2, messages: i as u64 * 10, senders: 5 - i, ..EndpointInfo::default() }).collect();
        // memmap: every view by its title, a task by its line, the bar and the ranges by their words.
        let mut map = memmap::Memmap::new();
        map.refresh(&mut source).unwrap();
        for (title, view) in [("4 Quotas", memmap::View::Quotas), ("2 Kernel", memmap::View::Arena), ("3 Process", memmap::View::Process)] { on(&mut map, &mut source, size, title); assert_eq!(map.view, view); }
        source.vmap_requests.clear();
        on(&mut map, &mut source, size, "12 busy");
        assert_eq!((source.vmap_requests.as_slice(), map.procs.selected), ([12].as_slice(), 3));
        on(&mut map, &mut source, size, "Tab/1-4 view");
        assert_eq!(map.view, memmap::View::Quotas);
        on(&mut map, &mut source, size, "1 Physical");
        on(&mut map, &mut source, size, "m merge/raw");
        on(&mut map, &mut source, size, "z zoom to RAM");
        assert_eq!((map.merged, map.zoom), (false, true));
        on(&mut map, &mut source, size, "PgDn");
        assert!(map.list.selected > 5);
        assert_eq!(on(&mut map, &mut source, size, "q quit"), Flow::Quit);
        // ipc: sorted by the titles of its columns, an endpoint's holders, the graph of waits.
        let mut ipc = ipc::Ipc::new();
        ipc.refresh(&mut source).unwrap();
        on(&mut ipc, &mut source, size, "QUEUE");
        assert_eq!(ipc.sort, ipc::Sort::Queue);
        if size == WIDE { on(&mut ipc, &mut source, size, "MESSAGES"); assert_eq!(ipc.sort, ipc::Sort::Messages); }
        on(&mut ipc, &mut source, size, "  EP  SERVER");
        assert_eq!(ipc.sort, ipc::Sort::Index);
        on(&mut ipc, &mut source, size, "   3  loader");
        assert!(ipc.holders.is_none());
        on(&mut ipc, &mut source, size, "   3  loader");
        assert_eq!(ipc.holders.as_ref().map(|h| h.0), Some(3));
        on(&mut ipc, &mut source, size, "Server:");
        assert!(ipc.holders.is_none());
        on(&mut ipc, &mut source, size, "Enter holders");
        on(&mut ipc, &mut source, size, "Server:");
        on(&mut ipc, &mut source, size, "2 Waits");
        assert_eq!((ipc.view, ipc.holders.is_none()), (ipc::View::Waits, true));
        // caps: another task, what a revoke removes.
        let entry = |node, parent, pid, slot| AuthorityEntry { node, parent, pid, slot, kind: CAP_KIND_ENDPOINT as u32, rights: CAP_WRITE as u32, ..AuthorityEntry::default() };
        source.authority = Some(vec![entry(1, 0, 1, 1), entry(2, 1, 5, 1), entry(3, 1, 7, 2), entry(4, 0, 1, 2)]);
        let mut caps = caps::Caps::new(1);
        caps.refresh(&mut source).unwrap();
        on(&mut caps, &mut source, size, "slot  2");
        on(&mut caps, &mut source, size, "slot  1");
        on(&mut caps, &mut source, size, "slot  1");
        assert_eq!(caps.revoke.as_ref().map(|r| r.1.len()), Some(2));
        on(&mut caps, &mut source, size, "A revoke removes");
        assert!(caps.revoke.is_none());
        on(&mut caps, &mut source, size, "→ task");
        assert_eq!(caps.pid, 5);
        on(&mut caps, &mut source, size, "← task");
        on(&mut caps, &mut source, size, "2 Tree");
        assert_eq!((caps.pid, caps.view), (1, caps::View::Tree));
        // load and hw: their words, and hw's report by a drag.
        let mut load = load::LoadView::new();
        load.refresh(&mut source).unwrap();
        on(&mut load, &mut source, size, "2 10 min");
        on(&mut load, &mut source, size, "c per CPU/total");
        assert_eq!((load.slow, load.total), (true, true));
        assert_eq!(on(&mut load, &mut source, size, "q quit"), Flow::Quit);
        let mut hw = hw::Hw::new(hw::Local::default());
        hw.refresh(&mut source).unwrap();
        draw(&mut hw, size.0, 15);
        hw.pointer(5, 9, true, 0, &mut source);
        hw.pointer(5, 4, true, 0, &mut source);
        hw.pointer(5, 4, false, 0, &mut source);
        assert_eq!(hw.top, 5);
        on(&mut hw, &mut source, (size.0, 15), "PgUp");
        assert_eq!(hw.top, 0);
        on(&mut hw, &mut source, (size.0, 15), "Tab next section");
        assert!(hw.top > 0);
    }
}

#[test]
fn the_words_at_the_foot_take_the_lines_they_need() {
    let mut source = system();
    let mut top = top::Top::new();
    top.refresh(&mut source).unwrap();
    let last = |top: &mut top::Top, cols: usize, rows: usize| draw(top, cols, rows).pop().unwrap();
    assert_eq!(last(&mut top, 120, 30).trim_end(), " o sort (P/M/N/T)  S services  t tree  Enter details  k stop  r restart  + slower  - faster  q quit");
    // Narrower: on further lines, with nothing cut.
    for cols in 32..100 {
        let screen = draw(&mut top, cols, 40).join("\n");
        for word in ["S services", "t tree", "Enter details", "k stop", "r restart", "+ slower", "- faster", "q quit"] { assert!(screen.contains(word), "{word} at {cols}"); }
    }
    // A low screen keeps its lines for the tasks.
    let screen = draw(&mut top, 45, 11);
    assert!(screen[9].contains("busy") || screen[9].contains("loader"), "{screen:#?}");
    assert!(screen[10].contains("o sort"));
}
