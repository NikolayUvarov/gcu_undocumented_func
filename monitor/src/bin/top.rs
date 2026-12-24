#![no_std]
#![no_main]
// top: tasks, CPU and memory use from sysmon (monitor::top). The shell lends it a sysmon client and its client of
// init, through which k stops a task and r restarts a service.
mind::request!(REQUEST_SYSINFO | REQUEST_LIFECYCLE);

mind::entry!(main);
fn main(info: &'static mind::BootInfo) {
    mind::about!("top — tasks with their CPU and memory use, from sysmon.\nUsage: top\nP/M/N/T or o sort, S services, t tree, Enter details, k stop, r restart a service, +/- interval, q or Esc quit.\nThe mouse or a finger: a press on a line, a title or a word at the foot, the wheel or a drag.");
    monitor::app::run(info, "TOP", &mut monitor::top::Top::new());
}
