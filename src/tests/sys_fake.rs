//! Simulated machine for `FAKESYS`.
//!
//! Every metric is simulated, so that the dashboard is reproducible in
//! containers, CI and VMs.

use serde::Deserialize;

use super::Rng;
use crate::system::info::{self, SysInfo};
use crate::system::{
    CpuSample, DiskSample, NetSample, ProcSample, RamSample, SysSource, TempSample, TempSource,
};

const PROCESSES: &str = include_str!("fixtures/sys-processes.json");
/// `/etc/os-release` of Debian 12.
const OS_RELEASE: &str = "\
PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"
NAME=\"Debian GNU/Linux\"
VERSION_ID=\"12\"
VERSION=\"12 (bookworm)\"
VERSION_CODENAME=bookworm
ID=debian
";

const CORES: usize = 4;
const RAM_TOTAL: u64 = 16 * 1024 * 1024 * 1024;
const SWAP_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
/// Highest CPU load of a quiet simulated process.
const PROCESS_CPU_MAX: f64 = 30.0;
/// Most processes busy at each sample: one at least, picked at random.
const BUSY_MAX: u64 = 2;
/// CPU load of a busy process: above the red mark of the Processes panel.
const BUSY_CPU: (f64, f64) = (40.0, 100.0);

/// The three simulated file systems, with their size and use
/// percent (`/boot/efi` included: the panel hides it). A small system disk
/// next to a large one for the blockchain: 8.5 GiB of 29 GiB and 1.2 TiB of
/// 1.8 TiB in use.
const DISKS: [(&str, &str, u64, f64); 3] = [
    ("/dev/sda1", "/", 29 << 30, 29.31),
    ("/dev/sda15", "/boot/efi", 124 << 20, 4.91),
    ("/dev/sda2", "/media/Blockchain", 18 * (1 << 40) / 10, 66.67),
];

#[derive(Deserialize)]
struct ProcessList {
    list: Vec<FixtureProcess>,
}

#[derive(Deserialize)]
struct FixtureProcess {
    pid: u32,
    mem: f64,
    user: String,
    command: String,
}

/// A machine that wanders around plausible values.
pub struct FakeSys {
    rng: Rng,
    cores: Vec<f64>,
    ram_used: f64,
    swap_used: f64,
    rx_total: u64,
    tx_total: u64,
    temperature: f64,
    processes: Vec<FixtureProcess>,
}

impl FakeSys {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let cores = (0..CORES).map(|_| rng.next_f64() * 100.0).collect();
        let processes = serde_json::from_str::<ProcessList>(PROCESSES)
            .expect("sys-processes fixture is valid")
            .list;
        Self {
            ram_used: RAM_TOTAL as f64 * (0.3 + 0.4 * rng.next_f64()),
            swap_used: SWAP_TOTAL as f64 * (0.05 + 0.3 * rng.next_f64()),
            rx_total: rng.below(1 << 40),
            tx_total: rng.below(1 << 38),
            temperature: 40.0 + rng.next_f64() * 30.0,
            cores,
            processes,
            rng,
        }
    }

    /// Moves `value` by up to `step` either way, within `[min, max]`.
    fn wander(&mut self, value: f64, step: f64, min: f64, max: f64) -> f64 {
        (value + (self.rng.next_f64() * 2.0 - 1.0) * step).clamp(min, max)
    }
}

impl SysSource for FakeSys {
    fn cpu(&mut self) -> CpuSample {
        for i in 0..self.cores.len() {
            self.cores[i] = self.wander(self.cores[i], 15.0, 0.0, 100.0);
        }
        CpuSample {
            per_core: self.cores.clone(),
        }
    }

    fn net(&mut self) -> NetSample {
        // Up to ~2 MB in, ~500 kB out per sample.
        self.rx_total += self.rng.below(2_000_000);
        self.tx_total += self.rng.below(500_000);
        NetSample {
            iface: Some("eth0".to_owned()),
            rx_total: self.rx_total,
            tx_total: self.tx_total,
        }
    }

    fn ram(&mut self) -> RamSample {
        let total = RAM_TOTAL as f64;
        self.ram_used = self.wander(self.ram_used, total * 0.02, total * 0.1, total * 0.95);
        let swap = SWAP_TOTAL as f64;
        self.swap_used = self.wander(self.swap_used, swap * 0.01, 0.0, swap * 0.6);
        RamSample {
            total: RAM_TOTAL,
            available: RAM_TOTAL - self.ram_used as u64,
            swap_total: SWAP_TOTAL,
            swap_used: self.swap_used as u64,
        }
    }

    fn disks(&mut self) -> Vec<DiskSample> {
        DISKS
            .iter()
            .map(|&(fs, mount, total, use_percent)| DiskSample {
                fs: fs.to_owned(),
                mount: mount.to_owned(),
                total,
                used: (total as f64 * use_percent / 100.0) as u64,
            })
            .collect()
    }

    fn processes(&mut self) -> Vec<ProcSample> {
        let rng = &mut self.rng;
        // The busy ones: the first 1 to `BUSY_MAX` of the processes shuffled.
        let mut order: Vec<usize> = (0..self.processes.len()).collect();
        rng.shuffle(&mut order);
        order.truncate(1 + rng.below(BUSY_MAX) as usize);
        self.processes
            .iter()
            .enumerate()
            .map(|(i, p)| ProcSample {
                pid: p.pid,
                cpu: if order.contains(&i) {
                    BUSY_CPU.0 + rng.next_f64() * (BUSY_CPU.1 - BUSY_CPU.0)
                } else {
                    rng.next_f64() * PROCESS_CPU_MAX
                },
                mem: p.mem,
                user: p.user.clone(),
                command: p.command.clone(),
            })
            .collect()
    }

    fn temperature(&mut self) -> TempSample {
        self.temperature = self.wander(self.temperature, 3.0, 40.0, 70.0);
        let hottest = self.temperature + self.rng.next_f64() * 10.0;
        TempSample {
            main: Some(self.temperature.round()),
            max: Some(hottest.round()),
            source: Some(TempSource::Package),
        }
    }

    /// A Debian 12 node.
    fn info(&mut self) -> SysInfo {
        SysInfo {
            os: info::os_name(OS_RELEASE),
            kernel: "6.1.0-18".into(),
            hostname: "minibolt".into(),
            upgraded: Some("28/11/2026".into()),
            tor: Some(Some("0.4.8.10".into())),
            ssh: Some(Some("9.2p1".into())),
            glibc: Some(Some("2.36".into())),
            openssl: Some(Some("3.0.15".into())),
        }
    }
}
