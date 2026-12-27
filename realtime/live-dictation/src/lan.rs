//! What the network mode of the local URL needs: its key and the addresses to give out.

#[cfg(any(test, not(target_os = "macos")))]
use std::path::Path;
use std::{
    io,
    net::{IpAddr, Ipv4Addr},
};

/// A new key from the system's secure random source.
pub fn new_key() -> io::Result<String> {
    let mut bytes = [0; 24];
    #[cfg(not(windows))]
    io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut bytes)?;
    #[cfg(windows)]
    {
        use windows::Win32::Security::Cryptography::{
            BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
        };
        // SAFETY: fills the slice it is given.
        unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?;
    }
    Ok(bytes.iter().fold("kw-".to_owned(), |mut key, byte| {
        key += &format!("{byte:02x}");
        key
    }))
}

/// Compares in a time that depends on the length of `given` only.
pub fn same(given: &str, key: &str) -> bool {
    let key = key.as_bytes();
    if key.is_empty() {
        return false;
    }
    let differences = given
        .bytes()
        .enumerate()
        .fold(given.len() ^ key.len(), |found, (i, byte)| {
            found | usize::from(byte ^ key[i % key.len()])
        });
    std::hint::black_box(differences) == 0
}

/// Whether the address belongs to a Tailscale network.
pub fn in_tailscale(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]),
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// The address this computer would use for the internet, and that of Tailscale. Choosing a
/// route sends nothing.
#[cfg(windows)]
pub fn interfaces() -> Vec<(String, Ipv4Addr)> {
    let mut found = Vec::new();
    for (name, far) in [
        ("default", "1.1.1.1:53"),
        ("tailscale", "100.100.100.100:53"),
    ] {
        let address = std::net::UdpSocket::bind("0.0.0.0:0")
            .and_then(|socket| socket.connect(far).and_then(|()| socket.local_addr()));
        if let Ok(std::net::SocketAddr::V4(address)) = address
            && !address.ip().is_loopback()
            && !found.iter().any(|(_, ip)| ip == address.ip())
        {
            found.push((name.to_owned(), *address.ip()));
        }
    }
    found
}

/// Whether another device can reach the computer through this interface: a network card,
/// something built on one, or Tailscale. Bridges of containers and virtual machines and
/// their tunnels are not.
#[cfg(any(test, not(target_os = "macos")))]
fn leads_outside(sys: &Path, name: &str, depth: u8) -> bool {
    let interface = sys.join(name);
    if name.starts_with("tailscale") || interface.join("device").exists() {
        return true;
    }
    depth < 3
        && std::fs::read_dir(&interface).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                (entry.file_name().to_str())
                    .and_then(|n| n.strip_prefix("lower_"))
                    .is_some_and(|lower| leads_outside(sys, lower, depth + 1))
            })
        })
}

/// The IPv4 addresses of the interfaces that are up, with their names.
#[cfg(not(windows))]
pub fn interfaces() -> Vec<(String, Ipv4Addr)> {
    let mut found = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `list` is filled on success and freed below.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return found;
    }
    let mut next = list;
    // SAFETY: the entries, their names and addresses live until `freeifaddrs`, and an
    // address of the family AF_INET is a `sockaddr_in`.
    unsafe {
        while let Some(entry) = next.as_ref() {
            next = entry.ifa_next;
            let up = entry.ifa_flags & (libc::IFF_UP | libc::IFF_RUNNING) as u32
                == (libc::IFF_UP | libc::IFF_RUNNING) as u32;
            if !up
                || entry.ifa_addr.is_null()
                || i32::from((*entry.ifa_addr).sa_family) != libc::AF_INET
            {
                continue;
            }
            let address = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
            let ip = Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr));
            let name = std::ffi::CStr::from_ptr(entry.ifa_name);
            if !ip.is_loopback() && !ip.is_link_local() {
                found.push((name.to_string_lossy().into_owned(), ip));
            }
        }
        libc::freeifaddrs(list);
    }
    found
}

/// The addresses to use from another device: of the network cards, which macOS calls `en`,
/// and of Tailscale, whose tunnel has a name like any other. Bridges of virtual machines and
/// other tunnels are left out.
#[cfg(target_os = "macos")]
pub fn addresses() -> Vec<Ipv4Addr> {
    interfaces()
        .into_iter()
        .filter(|&(ref name, ip)| name.starts_with("en") || in_tailscale(ip.into()))
        .map(|(_, ip)| ip)
        .collect()
}

/// The addresses to use from another device.
#[cfg(not(target_os = "macos"))]
pub fn addresses() -> Vec<Ipv4Addr> {
    let sys = Path::new("/sys/class/net");
    interfaces()
        .into_iter()
        .filter(|(name, _)| cfg!(windows) || leads_outside(sys, name, 0))
        .map(|(_, ip)| ip)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_long_distinct_and_compared_whole() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert_eq!(a.len(), 3 + 48);
        assert_ne!(a, b);
        assert!(same(&a, &a));
        for wrong in ["", "kw-", &b, &a[..a.len() - 1], &format!("{a}0")] {
            assert!(!same(wrong, &a), "{wrong}");
        }
        assert!(!same("", ""));
    }

    #[test]
    fn bridges_of_containers_are_left_out() {
        let sys = std::env::temp_dir().join(format!("kwisprx-net-{}", std::process::id()));
        for path in [
            "enp1s0/device",
            "br0/lower_enp1s0",
            "docker0/lower_veth1",
            "veth1",
            "tun0",
            "tailscale0",
        ] {
            std::fs::create_dir_all(sys.join(path)).unwrap();
        }
        let outside: Vec<_> = ["enp1s0", "br0", "docker0", "veth1", "tun0", "tailscale0"]
            .into_iter()
            .filter(|name| leads_outside(&sys, name, 0))
            .collect();
        assert_eq!(outside, ["enp1s0", "br0", "tailscale0"]);
        std::fs::remove_dir_all(sys).unwrap();
    }

    #[test]
    fn addresses_of_tailscale_are_told_from_others() {
        for ip in [
            "100.64.0.1",
            "100.127.255.254",
            "fd7a:115c:a1e0::1",
            "::ffff:100.64.0.1",
        ] {
            assert!(in_tailscale(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "100.63.0.1",
            "100.128.0.1",
            "192.168.1.2",
            "127.0.0.1",
            "fd00::1",
        ] {
            assert!(!in_tailscale(ip.parse().unwrap()), "{ip}");
        }
    }
}
