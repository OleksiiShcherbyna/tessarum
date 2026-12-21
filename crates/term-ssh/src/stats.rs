//! Server load for the status bar: read from `/proc` over a one-off command.

/// The command to run on the server. Works on Linux; elsewhere the output does not parse and no
/// numbers are shown.
pub const COMMAND: &str = "cat /proc/loadavg; head -n1 /proc/stat; \
grep -E '^(MemTotal|MemAvailable):' /proc/meminfo; df -P / | tail -n1";

/// One reading.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Load average over one minute.
    pub load: f32,
    /// Busy and total CPU time since boot, in ticks.
    pub cpu: (u64, u64),
    /// Memory in use, percent.
    pub memory: f32,
    /// How full the root disk is, percent.
    pub disk: f32,
}

impl Reading {
    /// Reads the output of [`COMMAND`]. `None` when it does not look like Linux.
    pub fn parse(out: &str) -> Option<Self> {
        let mut lines = out.lines();
        let load: f32 = lines.next()?.split_whitespace().next()?.parse().ok()?;
        let cpu_line = lines.next()?;
        let mut ticks = cpu_line.split_whitespace();
        if ticks.next()? != "cpu" {
            return None;
        }
        let t: Vec<u64> = ticks.filter_map(|v| v.parse().ok()).collect();
        if t.len() < 5 {
            return None;
        }
        let total: u64 = t.iter().take(8).sum();
        let idle = t[3] + t[4];
        let (mut mem_total, mut mem_free) = (None, None);
        let mut disk = None;
        for line in lines {
            let mut w = line.split_whitespace();
            match w.next() {
                Some("MemTotal:") => mem_total = w.next().and_then(|v| v.parse::<f64>().ok()),
                Some("MemAvailable:") => mem_free = w.next().and_then(|v| v.parse::<f64>().ok()),
                Some(_) => {
                    // `df -P`: filesystem, blocks, used, available, capacity, mount.
                    let cap = line.split_whitespace().nth(4);
                    disk = cap
                        .and_then(|c| c.strip_suffix('%'))
                        .and_then(|c| c.parse::<f32>().ok());
                }
                None => {}
            }
        }
        let (mt, mf) = (mem_total?, mem_free?);
        if mt <= 0.0 {
            return None;
        }
        Some(Self {
            load,
            cpu: (total.saturating_sub(idle), total),
            memory: (((mt - mf) / mt) * 100.0) as f32,
            disk: disk?,
        })
    }

    /// CPU use in percent between an earlier reading and this one.
    pub fn cpu_since(&self, earlier: &Reading) -> Option<f32> {
        let busy = self.cpu.0.checked_sub(earlier.cpu.0)?;
        let total = self.cpu.1.checked_sub(earlier.cpu.1)?;
        (total > 0).then(|| (busy as f32 / total as f32 * 100.0).clamp(0.0, 100.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: &str = "0.52 0.58 0.59 1/467 12345\n\
cpu  100 0 50 800 50 0 0 0 0 0\n\
MemTotal:       16000000 kB\n\
MemAvailable:    4000000 kB\n\
/dev/sda1 100000 42000 58000 42% /\n";

    #[test]
    fn a_linux_reading_is_understood() {
        let r = Reading::parse(OUT).expect("reading");
        assert_eq!(r.load, 0.52);
        assert_eq!(r.cpu, (150, 1000));
        assert!((r.memory - 75.0).abs() < 0.01);
        assert_eq!(r.disk, 42.0);
    }

    #[test]
    fn cpu_use_comes_from_two_readings() {
        let a = Reading::parse(OUT).expect("a");
        let b = Reading {
            cpu: (350, 1400),
            ..a.clone()
        };
        let pct = b.cpu_since(&a).expect("pct");
        assert!((pct - 50.0).abs() < 0.01);
        assert_eq!(a.cpu_since(&b), None);
    }

    #[test]
    fn other_systems_give_nothing() {
        assert_eq!(Reading::parse("Darwin\n"), None);
        assert_eq!(Reading::parse(""), None);
    }
}
