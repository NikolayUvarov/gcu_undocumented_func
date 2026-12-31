// STAT: versioned, bounded snapshots of kernel state for observers (MC-10.2). Records never carry authority, task
// memory contents or physical addresses of task memory.
use super::*;

const HEADER: usize = core::mem::size_of::<StatHeader>();

// Writes records into the caller's buffer after the header; counts the ones that did not fit.
struct Out<'a> { space: &'a paging::Space, base: usize, capacity: usize, size: usize, count: usize, total: usize, skip: usize, fault: bool }
impl Out<'_> {
    fn push<T: Copy>(&mut self, record: T) {
        self.total += 1;
        if self.total <= self.skip { return; } // before the first record asked for (a later page)
        let offset = HEADER + self.count * self.size;
        if offset + self.size > self.capacity || self.fault { return; }
        let bytes = unsafe { core::slice::from_raw_parts((&record as *const T).cast::<u8>(), self.size) };
        if copy_out(self.space, self.base + offset, bytes) { self.count += 1; } else { self.fault = true; }
    }
    fn finish(self) -> Result<usize, usize> {
        let header = StatHeader { version: STAT_VERSION, record_size: self.size as u32, count: self.count as u32, total: self.total as u32 };
        let bytes = unsafe { core::slice::from_raw_parts((&header as *const StatHeader).cast::<u8>(), HEADER) };
        if self.fault || !copy_out(self.space, self.base, bytes) { Err(ERR_INVALID) } else { Ok(self.count) }
    }
}

// Largest block the kernel arena could still allocate (page-aligned), found by trying: the allocator keeps no list of
// its free blocks to read. Runs under the scheduler lock, so nothing allocates meanwhile.
fn largest_free(free: usize) -> usize {
    let (mut low, mut high) = (0usize, free.next_multiple_of(4096) + 4096);
    while high - low > 4096 {
        let mid = (low + (high - low) / 2) & !4095;
        if mid <= low { break; }
        let layout = core::alloc::Layout::from_size_align(mid, 4096).unwrap();
        let mut heap = crate::ALLOCATOR.lock();
        match heap.allocate_first_fit(layout) { Ok(block) => { unsafe { heap.deallocate(block, layout); } low = mid; } Err(()) => high = mid }
    }
    low
}

pub(super) fn wait_of(state: State, running: bool, tasks: &Table<TaskBox>) -> (u8, u32) {
    if running { return (WAIT_RUNNING, 0); }
    match state {
        State::BlockedSend(ep) => (WAIT_SEND, ep as u32),
        State::BlockedRecv(ep) => (WAIT_RECEIVE, ep as u32),
        State::BlockedReply(server) => (WAIT_REPLY, tasks[server].as_ref().map_or(0, |t| t.pid as u32)),
        State::Sleeping(_) => (WAIT_SLEEP, 0),
        State::BlockedIrq(irq) => (WAIT_IRQ, irq as u32),
        State::BlockedFlush => (WAIT_FLUSH, 0),
        State::BlockedFutex => (WAIT_FUTEX, 0),
        State::Exited => (WAIT_EXITED, 0),
        State::Ready | State::Empty => (WAIT_NONE, 0),
    }
}

impl Scheduler {
    pub(super) fn stat(&self, slot: usize, request: &SyscallMailbox) -> Result<usize, usize> {
        let (class, argument) = (request.arg1, request.msg[1]);
        let size = match class {
            STAT_TASKS => core::mem::size_of::<StatTask>(), STAT_CPUS => core::mem::size_of::<StatCpu>(), STAT_MEMORY => core::mem::size_of::<StatMemory>(),
            STAT_PHYSMAP => core::mem::size_of::<StatPhys>(), STAT_VMAP => core::mem::size_of::<StatRegion>(), STAT_CAPS => core::mem::size_of::<StatCap>(),
            STAT_ENDPOINTS => core::mem::size_of::<StatEndpoint>(), STAT_IRQS => core::mem::size_of::<StatIrq>(), STAT_DEVICES => core::mem::size_of::<StatDevice>(),
            STAT_KERNEL_LINES => core::mem::size_of::<StatLine>(),
            _ => return Err(ERR_INVALID),
        };
        if request.msg[0] < HEADER { return Err(ERR_INVALID); }
        let mut out = Out { space: &self.tasks[slot].as_ref().unwrap().space, base: request.arg2, capacity: request.msg[0], size, count: 0, total: 0, skip: request.msg[2], fault: false };
        let pid_of = |index: usize| if index == 0 { 0 } else { self.tasks[self.leader(index)].as_ref().map_or(0, |t| t.pid) };
        // The task that uses a capability: the holder of its most recently derived copy (init keeps the copies it granted,
        // to restart a driver; the driver's copy derives from it), and how many live tasks hold a copy.
        let holder = |test: &dyn Fn(&Capability) -> bool| {
            let (mut newest, mut pid, mut holders) = (0u64, 0u64, 0u32);
            for task in self.tasks.iter().flatten().filter(|t| t.state != State::Exited) {
                let mut held = false;
                for (index, cap) in task.cspace.iter().enumerate() {
                    if !cap.as_ref().is_some_and(test) { continue; }
                    held = true;
                    if task.nodes[index].id >= newest { newest = task.nodes[index].id; pid = task.pid; }
                }
                holders += held as u32;
            }
            (pid, holders)
        };
        match class {
            STAT_TASKS => {
                // Quota use of every task in one pass, as used_tasks and used_endpoints count it: those pass over every
                // task each, and a pass per task held the scheduler lock long with many tasks (171-KRN-0009).
                let len = self.tasks.len();
                let (mut tasks_used, mut endpoints_used): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
                if tasks_used.try_reserve_exact(len).is_err() || endpoints_used.try_reserve_exact(len).is_err() { return Err(ERR_NO_MEMORY); }
                tasks_used.resize(len, 0); endpoints_used.resize(len, 0);
                let owner = |(slot, pid): (usize, u64)| (slot < len && self.tasks[slot].as_ref().is_some_and(|t| t.pid == pid)).then_some(slot);
                for task in self.tasks.iter().flatten().filter(|t| t.state != State::Exited) {
                    if let Some(parent) = task.parent.and_then(owner) { tasks_used[parent] += 1 + task.quota_tasks; endpoints_used[parent] += task.quota_endpoints; }
                }
                for ep in (FIRST_ENDPOINT..self.endpoints.len()).filter(|&e| self.endpoints[e]) {
                    if let Some(creator) = self.endpoint_owner[ep].and_then(owner) { endpoints_used[creator] += 1; }
                }
                for (index, task) in self.tasks.iter().enumerate().skip(1) {
                    let Some(task) = task.as_ref().filter(|t| t.thread_of.is_none()) else { continue };
                    let running = self.current.iter().any(|&c| c != 0 && self.leader(c) == index);
                    let (wait, wait_on) = wait_of(task.state, running, &self.tasks);
                    let mut name = [0u8; NAME_MAX]; name[..task.name.len as usize].copy_from_slice(&task.name.bytes[..task.name.len as usize]);
                    let alive = task.state != State::Exited;
                    let (mut run_ns, mut runs, mut ticks, mut calls, mut sends, mut receives, mut kbytes) =
                        (task.run_ns, task.runs, task.ticks, task.calls, task.sends, task.receives, kernel_bytes(task));
                    for th in self.tasks.iter().flatten().filter(|t| t.thread_of == Some((index, task.pid)) && t.state != State::Exited) {
                        run_ns += th.run_ns; runs += th.runs; ticks += th.ticks; calls += th.calls; sends += th.sends; receives += th.receives; kbytes += kernel_bytes(th);
                    }
                    out.push(StatTask {
                        pid: task.pid, parent: task.parent.map_or(0, |p| p.1), name, wait, cpu: task.home as u8, service: task.service as u8, screen: task.screen.is_some() as u8, wait_on,
                        run_ns, runs, ticks, calls, sends, receives, started_ns: task.started_ns,
                        heap_bytes: task.heap.bytes() as u64, heap_blocks: task.heap.block_count() as u32, caps: task.cspace.iter().flatten().count() as u32,
                        shared_bytes: task.heap.shared_bytes() as u64, retained_bytes: task.heap.retained as u64,
                        image_bytes: (rw_image_bytes(task) + task.ro_charged) as u64, stack_bytes: task._stack.len() as u64, screen_bytes: task.screen.as_ref().map_or(0, |s| s.len() as u64),
                        quota_tasks: task.quota_tasks as u16, used_tasks: if alive { tasks_used[index] as u16 } else { 0 },
                        quota_endpoints: task.quota_endpoints as u16, used_endpoints: if alive { endpoints_used[index] as u16 } else { 0 },
                        band: task.band, throttled: (!self.has_budget(index, 0)) as u8, focus: (index == self.foreground) as u8, reserved: 0,
                        budget_ns: task.budget_ns, period_ns: task.period_ns,
                        kernel_bytes: kbytes as u64,
                        memory_quota: task.memory_quota as u64, memory_used: task.memory_tree as u64,
                    });
                }
            }
            STAT_CPUS => for index in 0..cpu::COUNT.load(Ordering::Acquire) {
                let a = &self.accounting;
                out.push(StatCpu { apic_id: cpu::apic_id(index), online: cpu::ONLINE[index].load(Ordering::Acquire) as u32, ticks: cpu::TICKS[index].load(Ordering::Relaxed),
                    // Time since the CPU's last switch counts too: an idle CPU may not switch for long (no tick).
                    busy_ns: a.busy_ns[index] + if self.current[index] != 0 { crate::clock::now_ns().saturating_sub(a.last_switch[index]) } else { 0 },
                    idle_ns: a.idle_ns[index] + if self.current[index] == 0 { crate::clock::now_ns().saturating_sub(a.last_switch[index]) } else { 0 }, interrupts: a.interrupts[index], switches: a.switches[index], current_pid: pid_of(self.current[index]),
                    xsave: crate::context::saved_state() });
            },
            STAT_MEMORY => {
                let (used, free) = { let heap = crate::ALLOCATOR.lock(); (heap.used(), heap.free()) };
                let mut m = StatMemory { arena: self.boot.heap_len as u64, used: used as u64, free: free as u64, dma_limit: DMA_LIMIT as u64, objects_limit: DETACHED_MAX_BYTES as u64,
                    largest_free: if argument == 1 { largest_free(free) as u64 } else { 0 }, tasks_limit: QUOTA_MAX as u32, endpoints_limit: QUOTA_MAX as u32, ..Default::default() };
                m.images = self.shared_images.iter().map(|i| i.bytes as u64).sum();
                for task in self.tasks.iter().flatten() {
                    m.images += rw_image_bytes(task) as u64; m.stacks += task._stack.len() as u64;
                    m.task_pages += (task.context.len() + task._exit.len() + task.abi.len()) as u64;
                    m.screens += task.screen.as_ref().map_or(0, |s| s.len() as u64); m.heaps += task.heap.bytes() as u64; if task.thread_of.is_none() { m.tasks += 1; }
                    m.page_tables += (task.space.table_count() * 4096) as u64; m.shared += task.heap.shared_bytes() as u64;
                }
                m.objects = self.orphans.iter().map(|o| o.region.len() as u64).sum();
                m.dma = self.dma.iter().filter(|r| !r.from_frames()).map(|r| r.len() as u64).sum(); // the arena's, as its limit
                let (frames, frames_free) = crate::frames::stats(); m.frames = frames as u64; m.frames_free = frames_free as u64;
                m.endpoints = (FIRST_ENDPOINT..self.endpoints.len()).filter(|&e| self.endpoints[e]).count() as u64;
                out.push(m);
            }
            STAT_PHYSMAP => {
                for index in 0..self.boot.memory_map_len { out.push(unsafe { *self.boot.memory_map.add(index) }); }
                let pages = |bytes: usize| bytes.div_ceil(4096) as u64;
                #[cfg(not(target_arch = "wasm64"))]
                let (kernel_start, kernel_end) = { extern "C" { static __kernel_end: u8; } (crate::_start as *const () as usize, core::ptr::addr_of!(__kernel_end) as usize) };
                // On wasm, the module's own data and stack below the page's heap base (215-PRT-0017).
                #[cfg(target_arch = "wasm64")]
                let (kernel_start, kernel_end) = (0, crate::arch::run::mind_heap_base() as usize);
                out.push(StatPhys { kind: PHYS_KERNEL, index: 0, start: kernel_start as u64, pages: pages(kernel_end - kernel_start) });
                out.push(StatPhys { kind: PHYS_ARENA, index: 0, start: self.boot.heap_ptr as u64, pages: pages(self.boot.heap_len) });
                out.push(StatPhys { kind: PHYS_FRAMEBUFFER, index: 0, start: self.boot.fb_ptr as u64, pages: pages(frame_bytes(&self.boot)) });
                out.push(StatPhys { kind: PHYS_AP_TRAMPOLINE, index: 0, start: self.boot.ap_trampoline as u64, pages: 1 });
                for (index, image) in self.boot.images().enumerate() { out.push(StatPhys { kind: PHYS_BOOT_IMAGE, index: index as u32, start: image.data as u64, pages: pages(image.len) }); }
                for (index, device) in self.devices.iter().enumerate() {
                    for bar in device.bars.iter().filter(|b| b.size != 0 && !b.io) { out.push(StatPhys { kind: PHYS_PCI_BAR, index: index as u32, start: bar.base, pages: pages(bar.size as usize) }); }
                }
            }
            STAT_VMAP | STAT_CAPS => {
                let target = self.find(argument as u64).ok_or(ERR_NOT_FOUND)?;
                let task = self.tasks[target].as_ref().unwrap();
                if class == STAT_VMAP {
                    task.space.regions(|start, size, writable, executable, device| {
                        let kind = match start {
                            a if a >= paging::USER_HEAP => match task.heap.kind_at(a) { Some((true, _)) => REGION_HEAP, Some((false, true)) => REGION_DEVICE, _ if device => REGION_DEVICE, _ => REGION_SHARED },
                            a if a >= paging::USER_EXIT => REGION_EXIT,
                            a if a >= paging::USER_MAILBOX => REGION_MAILBOX,
                            a if a >= paging::USER_INFO => REGION_INFO,
                            a if a >= paging::USER_SCREEN => REGION_SCREEN,
                            a if a >= paging::USER_STACK => REGION_STACK,
                            _ => REGION_IMAGE,
                        };
                        // The page below the stack is left unmapped on purpose: an overflow faults there.
                        if kind == REGION_STACK && start == paging::USER_STACK { out.push(StatRegion { start: (start - 4096) as u64, size: 4096, kind: REGION_GUARD, flags: 0 }); }
                        out.push(StatRegion { start: start as u64, size: size as u64, kind, flags: REGION_READ | if writable { REGION_WRITE } else { 0 } | if executable { REGION_EXECUTE } else { 0 } });
                    });
                } else {
                    for index in 1..task.cspace.len() {
                        let Some(cap) = task.cspace[index] else { continue };
                        let endpoint = if let Capability::Endpoint(ep, ..) = cap { ep as u32 } else { 0 };
                        let (kind, rights, size, badge) = match cap {
                            Capability::Endpoint(_, rights, badge) => (CAP_KIND_ENDPOINT, rights as u32, 0, badge as u32),
                            Capability::Memory(_, size, rights) => (CAP_KIND_MEMORY, rights as u32, size as u64, 0),
                            Capability::Dma(_, size) => (CAP_KIND_DMA, 0, size as u64, 0),
                            Capability::Mmio(_, size) => (CAP_KIND_MMIO, 0, size as u64, 0),
                            Capability::IoPorts(base, count) => (CAP_KIND_PORTS, base as u32, count as u64, 0),
                            Capability::Interrupt(irq) => (CAP_KIND_IRQ, irq as u32, 0, 0),
                            Capability::Input => (CAP_KIND_INPUT, 0, 0, 0), Capability::Display => (CAP_KIND_DISPLAY, 0, 0, 0),
                            Capability::Spawn => (CAP_KIND_SPAWN, 0, 0, 0), Capability::Reply(..) => (CAP_KIND_REPLY, 0, 0, 0),
                            Capability::Platform => (CAP_KIND_PLATFORM, 0, 0, 0), Capability::Control => (CAP_KIND_CONTROL, 0, 0, 0),
                            Capability::Restart => (CAP_KIND_RESTART, 0, 0, 0), Capability::Observe => (CAP_KIND_OBSERVE, 0, 0, 0), Capability::Escrow(kind) => (CAP_KIND_ESCROW, kind as u32, 0, 0), Capability::Firmware => (CAP_KIND_FIRMWARE, 0, 0, 0), Capability::Console(index) => (CAP_KIND_CONSOLE, index as u32, 0, 0), Capability::Node(index) => (CAP_KIND_NODE, index as u32, 0, 0),
                            Capability::Text(_, pid) => (CAP_KIND_TEXT, 0, pid, 0),
                        };
                        let generation = if index < SLOT_DYNAMIC { 0 } else { task.generations[index] };
                        out.push(StatCap { slot: index as u32, generation, kind: kind as u32, rights, size, badge, endpoint, node: task.nodes[index].id, parent: task.nodes[index].parent });
                    }
                }
            }
            // One pass over every live task's capabilities for all endpoints: a pass per endpoint held the scheduler lock
            // for milliseconds with many tasks (171-KRN-0009). Per task, as `holder` counts: tasks, not copies.
            STAT_ENDPOINTS => {
                #[derive(Clone, Copy)]
                struct Seen { receivers: u32, holders: u32, senders: u32, receiving: u32, newest: u64, server: u64, reader: usize, holder: usize }
                const NONE: Seen = Seen { receivers: 0, holders: 0, senders: 0, receiving: 0, newest: 0, server: 0, reader: usize::MAX, holder: usize::MAX };
                let mut seen: Vec<Seen> = Vec::new();
                if seen.try_reserve_exact(self.endpoints.len()).is_err() { return Err(ERR_NO_MEMORY); }
                seen.resize(self.endpoints.len(), NONE);
                for (slot, task) in self.tasks.iter().enumerate() {
                    let Some(task) = task.as_ref().filter(|t| t.state != State::Exited) else { continue };
                    if let State::BlockedSend(ep) = task.state { seen[ep].senders += 1; }
                    if let State::BlockedRecv(ep) = task.state { seen[ep].receiving += 1; }
                    for (index, cap) in task.cspace.iter().enumerate() {
                        let Some(Capability::Endpoint(ep, rights, _)) = *cap else { continue };
                        let Some(s) = seen.get_mut(ep) else { continue };
                        if s.holder != slot { s.holder = slot; s.holders += 1; }
                        if rights & CAP_READ == 0 { continue; }
                        if s.reader != slot { s.reader = slot; s.receivers += 1; }
                        if task.nodes[index].id >= s.newest { s.newest = task.nodes[index].id; s.server = task.pid; }
                    }
                }
                for ep in (FIRST_ENDPOINT..self.endpoints.len()).filter(|&e| self.endpoints[e]) {
                    let (c, s) = (self.accounting.endpoint[ep], seen[ep]);
                    out.push(StatEndpoint {
                        index: ep as u32, receivers: s.receivers, waiting_senders: s.senders, waiting_receivers: s.receiving,
                        creator: self.endpoint_owner[ep].map_or(0, |o| o.1), messages: c.messages, busy: c.busy, timeouts: c.timeouts,
                        server: s.server, holders: s.holders,
                        irq: self.irq_bind.iter().position(|line| line.iter().flatten().any(|b| b.ep == ep)).map_or(0, |line| line as u32),
                    });
                }
            }
            // PIC lines 1..15, then the MSI-X vectors handed out (lines 16..31), then the node lines lent past them (205-KRN-0398).
            STAT_IRQS => for line in (1..16u8).filter(|&l| l != 2).chain((0..MSI_VECTORS).filter(|&i| self.msi[i].is_some()).map(|i| (MSI_FIRST + i) as u8))
                .chain((MSI_FIRST + MSI_VECTORS..LINES).filter(|&l| self.tasks.iter().flatten().any(|t| t.cspace.contains(&Some(Capability::Interrupt(l as u8))))).map(|l| l as u8)) {
                let (holder, holders) = holder(&|c| *c == Capability::Interrupt(line));
                let mut endpoints = [0u32; IRQ_SHARERS];
                for (out, b) in endpoints.iter_mut().zip(self.irq_bind[line as usize].iter().flatten()) { *out = b.ep as u32; }
                out.push(StatIrq { line: line as u32, endpoint: endpoints[0], masked: (interrupts::irq_masked(line) || (line as usize).checked_sub(MSI_FIRST).is_some_and(|v| self.storms[v].masked)) as u32, holders,
                    holder, count: self.accounting.irqs[line as usize], endpoints });
            },
            // The kept lines from sequence number `argument` on, oldest first (000-KRN-0286).
            STAT_KERNEL_LINES => for seq in (argument as u64).max(self.lines_next.saturating_sub(STAT_LINES as u64))..self.lines_next {
                out.push(self.lines[(seq % STAT_LINES as u64) as usize]);
            },
            STAT_DEVICES => for device in self.devices.iter() {
                let (mut bar_sizes, mut io_bars) = ([0u64; 6], 0u32);
                for (index, (size, bar)) in bar_sizes.iter_mut().zip(device.bars.iter()).enumerate() { *size = bar.size; if bar.io && bar.size != 0 { io_bars |= 1 << index; } }
                let owns = |c: &Capability| device.bars.iter().any(|b| b.size != 0 && match *c {
                    Capability::Mmio(base, _) => !b.io && base as u64 >= b.base && (base as u64) < b.base + b.size,
                    Capability::IoPorts(base, _) => b.io && base as u64 >= b.base && (base as u64) < b.base + b.size,
                    _ => false,
                });
                out.push(StatDevice { class: device.class, irq: device.irq as u32, bar_sizes, holder: holder(&owns).0, location: device.location(), io_bars });
            },
            _ => unreachable!(),
        }
        out.finish()
    }
}
