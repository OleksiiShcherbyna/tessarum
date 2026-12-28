//! The TCP ports that the programs started by a process are listening on, such as the
//! development server an assistant has started.

use std::collections::{BTreeSet, HashMap, HashSet};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// Whether any of `roots` has started a program that still runs.
pub fn any_children(roots: &[u32]) -> bool {
    if roots.is_empty() {
        return false;
    }
    let Some(mut system) = System::new().ok() else {
        return false;
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system.processes().values().any(|p| {
        p.thread_kind().is_none() && p.parent().is_some_and(|of| roots.contains(&of.as_u32()))
    })
}

/// For each of `roots`, the ports its descendants listen on, lowest first. The root itself is
/// left out: what an assistant opens for its own use is not news.
pub fn listening_ports(roots: &[u32]) -> Vec<Vec<u16>> {
    let Some(mut system) = System::new().ok() else {
        return vec![Vec::new(); roots.len()];
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, process) in system.processes() {
        // Linux lists threads as processes too.
        if process.thread_kind().is_some() {
            continue;
        }
        if let Some(parent) = process.parent() {
            children
                .entry(parent.as_u32())
                .or_default()
                .push(pid.as_u32());
        }
    }
    let trees: Vec<HashSet<u32>> = roots.iter().map(|r| below(*r, &children)).collect();
    let all: HashSet<u32> = trees.iter().flatten().copied().collect();
    let ports = sockets(&all);
    trees
        .iter()
        .map(|tree| {
            let found: BTreeSet<u16> = ports
                .iter()
                .filter(|(pid, _)| tree.contains(pid))
                .map(|(_, port)| *port)
                .collect();
            found.into_iter().collect()
        })
        .collect()
}

fn below(root: u32, children: &HashMap<u32, Vec<u32>>) -> HashSet<u32> {
    let mut found = HashSet::new();
    let mut next = vec![root];
    while let Some(pid) = next.pop() {
        for child in children.get(&pid).into_iter().flatten() {
            if *child != root && found.insert(*child) {
                next.push(*child);
            }
        }
    }
    found
}

/// `(process, port)` of every listening socket of `pids`.
#[cfg(target_os = "linux")]
fn sockets(pids: &HashSet<u32>) -> Vec<(u32, u16)> {
    let mut listening: HashMap<u64, u16> = HashMap::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(text) = std::fs::read_to_string(table) {
            listening.extend(text.lines().skip(1).filter_map(proc_line));
        }
    }
    let mut found = Vec::new();
    for pid in pids {
        let Ok(open) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for fd in open.flatten() {
            let inode = std::fs::read_link(fd.path()).ok().and_then(|to| {
                to.to_str()?
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .parse()
                    .ok()
            });
            if let Some(port) = inode.and_then(|i: u64| listening.get(&i)) {
                found.push((*pid, *port));
            }
        }
    }
    found
}

/// The socket number and port of a line of `/proc/net/tcp` that is listening.
#[cfg(any(target_os = "linux", test))]
fn proc_line(line: &str) -> Option<(u64, u16)> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.get(3) != Some(&"0A") {
        return None;
    }
    let port = u16::from_str_radix(fields.get(1)?.rsplit_once(':')?.1, 16).ok()?;
    Some((fields.get(9)?.parse().ok()?, port))
}

#[cfg(target_os = "macos")]
fn sockets(pids: &HashSet<u32>) -> Vec<(u32, u16)> {
    if pids.is_empty() {
        return Vec::new();
    }
    let list: Vec<String> = pids.iter().map(u32::to_string).collect();
    let output = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-a", "-Fpn", "-p"])
        .arg(list.join(","))
        .stderr(std::process::Stdio::null())
        .output();
    output.map_or_else(
        |_| Vec::new(),
        |o| lsof(&String::from_utf8_lossy(&o.stdout)),
    )
}

/// `lsof -Fpn`: a `p` line names the process, the `n` lines after it its addresses.
#[cfg(any(target_os = "macos", test))]
fn lsof(text: &str) -> Vec<(u32, u16)> {
    let mut pid = None;
    let mut found = Vec::new();
    for line in text.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse().ok();
        } else if let Some(name) = line.strip_prefix('n')
            && let (Some(pid), Some(Ok(port))) =
                (pid, name.rsplit_once(':').map(|(_, p)| p.parse()))
        {
            found.push((pid, port));
        }
    }
    found
}

#[cfg(windows)]
fn sockets(pids: &HashSet<u32>) -> Vec<(u32, u16)> {
    use std::os::windows::process::CommandExt;
    if pids.is_empty() {
        return Vec::new();
    }
    let output = std::process::Command::new("netstat")
        .args(["-ano"])
        // No console window.
        .creation_flags(0x0800_0000)
        .output();
    output.map_or_else(
        |_| Vec::new(),
        |o| netstat(&String::from_utf8_lossy(&o.stdout)),
    )
}

/// Windows' `netstat -ano`. The word for listening is translated, so a listening socket is told
/// by its far address, which is all zeros.
#[cfg(any(windows, test))]
fn netstat(text: &str) -> Vec<(u32, u16)> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [kind, local, far, _, pid] = fields.as_slice() else {
                return None;
            };
            if *kind != "TCP" || !(*far == "0.0.0.0:0" || *far == "[::]:0") {
                return None;
            }
            let port = local.rsplit_once(':')?.1.parse().ok()?;
            Some((pid.parse().ok()?, port))
        })
        .collect()
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn sockets(_: &HashSet<u32>) -> Vec<(u32, u16)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_listings_are_read() {
        let line = "   0: 0100007F:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1";
        assert_eq!(proc_line(line), Some((4242, 3000)));
        assert_eq!(proc_line(&line.replace(" 0A ", " 01 ")), None);
        assert_eq!(lsof("p12\nn*:5173\nn[::1]:80\n"), [(12, 5173), (12, 80)]);
        let windows = "  TCP    0.0.0.0:3000    0.0.0.0:0    ПРОСЛУШИВАНИЕ    77\n  TCP    10.0.0.1:50000    1.2.3.4:443    ESTABLISHED    77\n";
        assert_eq!(netstat(windows), [(77, 3000)]);
    }

    /// Not a test by itself: the program that the test below starts, so that there is one that
    /// listens on every system.
    #[test]
    fn helper_listens() {
        if std::env::var_os("TESSARUM_LISTEN").is_none() {
            return;
        }
        let socket = std::net::TcpListener::bind("127.0.0.1:0").ok();
        if let Some(address) = socket.as_ref().and_then(|s| s.local_addr().ok()) {
            println!("\nport {}", address.port());
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }

    #[test]
    fn a_port_of_a_child_is_found() {
        use std::io::BufRead;
        let child = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args(["--exact", "listening::tests::helper_listens", "--nocapture"])
                .env("TESSARUM_LISTEN", "1")
                .stdout(std::process::Stdio::piped())
                .spawn()
        });
        assert!(child.is_ok(), "the test program starts");
        let Ok(mut child) = child else {
            return;
        };
        let port: Option<u16> = child.stdout.take().and_then(|out| {
            std::io::BufReader::new(out)
                .lines()
                .map_while(Result::ok)
                .find_map(|l| l.strip_prefix("port ")?.parse().ok())
        });
        let found = listening_ports(&[std::process::id()]);
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            port.is_some_and(|p| found[0].contains(&p)),
            "{port:?} {found:?}"
        );
    }
}
