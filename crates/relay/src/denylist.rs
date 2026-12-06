//! The operator's list of destinations nobody may reach through the relay.
//!
//! This is the answer to an abuse report: a site that is being attacked (or that simply does not
//! want traffic from the relay) is added here, and every account is kept away from it. The file
//! is read again when its modification time changes, so no restart is needed.
//!
//! ```text
//! # one entry per line; # starts a comment
//! victim.example.org        # exactly this name
//! *.victim.example.net      # this name and everything below it
//! 198.51.100.0/24           # an address range (IPv4 or IPv6)
//! 2001:db8::5               # one address
//! ```

use std::{
    collections::HashSet,
    net::IpAddr,
    path::PathBuf,
    str::FromStr,
    sync::{Arc, Mutex, RwLock},
    time::SystemTime,
};

use ipnet::IpNet;

use crate::target::embedded_ipv4;

/// What the list holds.
#[derive(Debug, Default)]
pub struct Denylist {
    names: HashSet<String>,
    /// Names whose subdomains (and the name itself) are all covered.
    suffixes: HashSet<String>,
    nets: Vec<IpNet>,
    /// How many lines were not understood.
    pub ignored: usize,
}

impl Denylist {
    pub fn parse(text: &str) -> Self {
        let mut list = Self::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if !list.add(line) {
                list.ignored += 1;
            }
        }
        list
    }

    fn add(&mut self, entry: &str) -> bool {
        if entry.contains('/') {
            return match IpNet::from_str(entry) {
                Ok(net) => {
                    self.nets.push(net);
                    true
                }
                Err(_) => false,
            };
        }
        if let Ok(ip) = IpAddr::from_str(entry) {
            self.nets.push(IpNet::from(ip));
            return true;
        }
        if let Some(suffix) = entry.strip_prefix("*.") {
            return match clean_name(suffix) {
                Some(name) => {
                    self.suffixes.insert(name);
                    true
                }
                None => false,
            };
        }
        match clean_name(entry) {
            Some(name) => {
                self.names.insert(name);
                true
            }
            None => false,
        }
    }

    /// Whether a name (lower case, no trailing dot) is listed, as itself or under a listed
    /// `*.suffix`.
    pub fn matches_name(&self, name: &str) -> bool {
        if self.names.contains(name) {
            return true;
        }
        let mut rest = name;
        loop {
            if self.suffixes.contains(rest) {
                return true;
            }
            match rest.split_once('.') {
                Some((_, tail)) => rest = tail,
                None => return false,
            }
        }
    }

    /// Whether an address lies in a listed range.
    pub fn matches_ip(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        if self.nets.iter().any(|net| net.contains(&ip)) {
            return true;
        }
        // An IPv6 address made from a listed IPv4 one (NAT64, 6to4) is that address.
        if let IpAddr::V6(v6) = ip
            && let Some(inner) = embedded_ipv4(v6)
        {
            let inner = IpAddr::V4(inner);
            return self.nets.iter().any(|net| net.contains(&inner));
        }
        false
    }

    pub fn len(&self) -> usize {
        self.names.len() + self.suffixes.len() + self.nets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn clean_name(text: &str) -> Option<String> {
    let name = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let valid = !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        });
    valid.then_some(name)
}

/// The list as loaded from its file, shared by every connection.
pub struct DenylistFile {
    path: Option<PathBuf>,
    current: RwLock<Arc<Denylist>>,
    modified: Mutex<Option<SystemTime>>,
}

impl DenylistFile {
    /// Reads the file now. A missing file is an empty list (it may be created later).
    pub fn load(path: Option<PathBuf>) -> Self {
        let file = Self {
            path,
            current: RwLock::new(Arc::new(Denylist::default())),
            modified: Mutex::new(None),
        };
        file.reload_if_changed();
        file
    }

    pub fn get(&self) -> Arc<Denylist> {
        Arc::clone(
            &self
                .current
                .read()
                .unwrap_or_else(|error| error.into_inner()),
        )
    }

    /// Reads the file again when its modification time is not the one last read. True when a new
    /// list was loaded.
    pub fn reload_if_changed(&self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        let modified = std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok();
        let mut seen = self
            .modified
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if *seen == modified {
            return false;
        }
        let list = match modified {
            // The file is gone (or was never there): nothing is listed.
            None => Denylist::default(),
            Some(_) => match std::fs::read_to_string(path) {
                Ok(text) => Denylist::parse(&text),
                Err(error) => {
                    tracing::warn!(%error, "the denylist file cannot be read, keeping the list in use");
                    return false;
                }
            },
        };
        tracing::info!(
            entries = list.len(),
            ignored = list.ignored,
            "denylist loaded"
        );
        *seen = modified;
        *self
            .current
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Arc::new(list);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "
# a comment
victim.example.org          # exactly this name
*.attacked.example.net
Mixed.CASE.example.com.
198.51.100.0/24
2001:db8::/32
203.0.113.7
bad entry here
10.0.0.0/33
*.
";

    #[test]
    fn entries_of_every_kind_are_read() {
        let list = Denylist::parse(SAMPLE);
        assert_eq!(list.len(), 6);
        assert_eq!(list.ignored, 3);
        assert!(list.matches_name("victim.example.org"));
        assert!(!list.matches_name("www.victim.example.org"));
        assert!(!list.matches_name("example.org"));
        assert!(list.matches_name("attacked.example.net"));
        assert!(list.matches_name("www.attacked.example.net"));
        assert!(list.matches_name("a.b.c.attacked.example.net"));
        assert!(!list.matches_name("notattacked.example.net"));
        assert!(!list.matches_name("example.net"));
        assert!(list.matches_name("mixed.case.example.com"));
        assert!(list.matches_ip("198.51.100.200".parse().unwrap()));
        assert!(!list.matches_ip("198.51.101.1".parse().unwrap()));
        assert!(list.matches_ip("2001:db8:1::1".parse().unwrap()));
        assert!(list.matches_ip("203.0.113.7".parse().unwrap()));
        assert!(!list.matches_ip("203.0.113.8".parse().unwrap()));
        // An IPv4 address behind an IPv6 mapping is the same address, and so is one made into
        // IPv6 by NAT64 or 6to4.
        assert!(list.matches_ip("::ffff:198.51.100.9".parse().unwrap()));
        assert!(list.matches_ip("64:ff9b::c633:6409".parse().unwrap()));
        assert!(list.matches_ip("2002:c633:6409::1".parse().unwrap()));
        assert!(list.matches_ip("::ffff:0:198.51.100.9".parse().unwrap()));
        assert!(!list.matches_ip("64:ff9b::c633:6501".parse().unwrap()));
        assert!(!list.matches_ip("2002:c633:6501::1".parse().unwrap()));
    }

    #[test]
    fn an_empty_list_matches_nothing() {
        let list = Denylist::parse("\n# nothing\n\n");
        assert!(list.is_empty());
        assert!(!list.matches_name("example.com"));
        assert!(!list.matches_ip("1.2.3.4".parse().unwrap()));
    }

    #[test]
    fn the_file_is_read_again_when_it_changes() {
        let dir = std::env::temp_dir().join(format!("sid-relay-denylist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("deny.txt");
        let _ = std::fs::remove_file(&path);
        let file = DenylistFile::load(Some(path.clone()));
        assert!(file.get().is_empty());
        assert!(!file.reload_if_changed());

        std::fs::write(&path, "one.example.com\n").unwrap();
        assert!(file.reload_if_changed());
        assert!(file.get().matches_name("one.example.com"));
        assert!(!file.reload_if_changed());

        // A change shows by the modification time, so make sure it differs.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&path, "two.example.com\n").unwrap();
        assert!(file.reload_if_changed());
        assert!(!file.get().matches_name("one.example.com"));
        assert!(file.get().matches_name("two.example.com"));

        std::fs::remove_file(&path).unwrap();
        assert!(file.reload_if_changed());
        assert!(file.get().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_path_means_no_list() {
        let file = DenylistFile::load(None);
        assert!(file.get().is_empty());
        assert!(!file.reload_if_changed());
    }
}
