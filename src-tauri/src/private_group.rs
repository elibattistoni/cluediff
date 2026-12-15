//! Whether a group is the user's own private one (Linux, CD-425).
//!
//! Debian, Ubuntu and Fedora give each user a main group of their own, with
//! nobody else in it, and Ubuntu lets that group write to every new folder
//! (umask 002). Such a folder is as safe as one only the user can write to;
//! [`crate::program`] asks here before it trusts one.
//!
//! The answer is yes only when the computer's own account files show it, and
//! those files are all there is: [`accounts_are_local`] checks that no other
//! source of accounts is set up (a company's LDAP, say), since one could add
//! members, and most can't be asked for the full list of their users. When
//! anything can't be read or understood the answer is no.

use std::path::Path;

/// True when `gid` is the main group of the user running ClueDiff, has no
/// other member, and is nobody else's main group.
pub(crate) fn is_private(gid: u32) -> bool {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    let (Some(sources), Some(passwd), Some(group)) = (
        read("/etc/nsswitch.conf"),
        read("/etc/passwd"),
        read("/etc/group"),
    ) else {
        return false;
    };
    // SAFETY: geteuid has no failure case and touches no memory.
    let me = unsafe { libc::geteuid() };
    accounts_are_local(&sources, &nothing_at) && is_only_mine(gid, me, &passwd, &group)
}

/// Sources of accounts that a system may list without using them, each with
/// the places that are missing or empty while it adds nobody. Ubuntu lists
/// both from the start.
const UNUSED_WHEN_EMPTY: &[(&str, &[&str])] = &[
    // Extra users, groups and memberships, and home folders of
    // systemd-homed (`man nss-systemd`, `man userdbctl`).
    (
        "systemd",
        &[
            "/etc/userdb",
            "/run/userdb",
            "/run/host/userdb",
            "/usr/local/lib/userdb",
            "/usr/lib/userdb",
            "/var/lib/systemd/home",
        ],
    ),
    // SSSD, for network accounts: its configuration, the socket it answers
    // on while it runs, and its cache, which is read even when it doesn't.
    (
        "sss",
        &[
            "/etc/sssd/sssd.conf",
            "/etc/sssd/conf.d",
            "/var/lib/sss/pipes/nss",
            "/var/lib/sss/mc",
        ],
    ),
];

/// True when `/etc/passwd` and `/etc/group` hold every account, by
/// `nsswitch` (the text of `/etc/nsswitch.conf`, which lists where the
/// system looks for them). `unused` tells whether a place is missing or
/// empty.
fn accounts_are_local(nsswitch: &str, unused: &dyn Fn(&Path) -> bool) -> bool {
    let (mut users, mut groups) = (false, false);
    for line in nsswitch.lines() {
        // As glibc reads it: a space ends the name too, with or without `:`,
        // and `#` starts a comment only at the start of a line. Later on it
        // is a source like any other, and so are the words after it.
        let ends = |c: char| c == ':' || c.is_whitespace();
        let Some((database, sources)) = line.trim().split_once(ends) else {
            continue;
        };
        let sources = sources.trim_start_matches(ends);
        match database {
            "passwd" => users = true,
            "group" => groups = true,
            // Where a user's other groups come from, when not from `group`.
            "initgroups" => {}
            _ => continue,
        }
        let local = without_actions(sources)
            .split_whitespace()
            .all(|source| match source {
                "files" => true,
                _ => UNUSED_WHEN_EMPTY
                    .iter()
                    .find(|(name, _)| *name == source)
                    .is_some_and(|(_, places)| places.iter().all(|at| unused(Path::new(at)))),
            });
        if !local {
            return false;
        }
    }
    users && groups
}

/// `sources` without what stands in brackets, e.g. `[NOTFOUND=return]`:
/// what to do after a source, not a source.
fn without_actions(sources: &str) -> String {
    let mut inside = false;
    sources
        .chars()
        .map(|c| {
            let hidden = inside || c == '[';
            inside = hidden && c != ']';
            if hidden { ' ' } else { c }
        })
        .collect()
}

/// True when there is nothing at `path`, or an empty folder. False when
/// that can't be told.
fn nothing_at(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
        }
        Ok(_) => false,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// True when, by the text of `/etc/passwd` and `/etc/group`, `gid` is the
/// main group of the user `me`, of no other user, and has no other member.
/// A line that can't be read makes it false.
fn is_only_mine(gid: u32, me: u32, passwd: &str, group: &str) -> bool {
    let (mut my_names, mut other_names) = (Vec::new(), Vec::new());
    let mut my_main = false;
    for line in entries(passwd) {
        // name:password:uid:gid:…
        let fields: Vec<&str> = line.split(':').collect();
        let (Some(uid), Some(main)) = (number(&fields, 2), number(&fields, 3)) else {
            return false;
        };
        if uid == me {
            my_names.push(fields[0]);
        } else {
            other_names.push(fields[0]);
        }
        if main == gid {
            if uid != me {
                return false;
            }
            my_main = true;
        }
    }
    let mut exists = false;
    for line in entries(group) {
        // name:password:gid:member,member
        let fields: Vec<&str> = line.split(':').collect();
        let (Some(id), Some(members)) = (number(&fields, 2), fields.get(3)) else {
            return false;
        };
        if id == gid {
            exists = true;
            let mut members = members.split(',').filter(|m| !m.is_empty());
            // Members are listed by name: one that another user has too
            // gives that user the group as well. A space counts: to glibc
            // `ann ` is another user than `ann`.
            if !members.all(|name| my_names.contains(&name) && !other_names.contains(&name)) {
                return false;
            }
        }
    }
    my_main && exists
}

/// The lines of an account file that hold an entry.
fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim_start)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// The id in the field `at`.
fn number(fields: &[&str], at: usize) -> Option<u32> {
    fields.get(at)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;
    use std::fs;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
                          ann:x:1000:1000:Ann:/home/ann:/bin/bash\n\
                          bob:x:1001:1001:Bob:/home/bob:/bin/bash\n";
    const GROUP: &str = "root:x:0:\nusers:x:100:ann,bob\nann:x:1000:\nbob:x:1001:\n";

    #[test]
    fn a_main_group_with_nobody_else_is_private() {
        assert!(is_only_mine(1000, 1000, PASSWD, GROUP));
        // The user may be listed as a member too.
        let listed = GROUP.replace("ann:x:1000:", "ann:x:1000:ann");
        assert!(is_only_mine(1000, 1000, PASSWD, &listed));
    }

    #[test]
    fn a_group_someone_else_is_in_is_not_private() {
        for members in ["bob", "ann,bob", "gone", "ann ", "ann ,ann"] {
            let shared = GROUP.replace("ann:x:1000:", &format!("ann:x:1000:{members}"));
            assert!(!is_only_mine(1000, 1000, PASSWD, &shared), "{members:?}");
        }
        // A second entry for the same group adds its members.
        let twice = format!("{GROUP}team:x:1000:bob\n");
        assert!(!is_only_mine(1000, 1000, PASSWD, &twice));
    }

    #[test]
    fn a_member_name_two_users_have_is_not_only_mine() {
        let listed = GROUP.replace("ann:x:1000:", "ann:x:1000:ann");
        let twice = format!("{PASSWD}ann:x:2000:2000::/:/bin/sh\n");
        assert!(!is_only_mine(1000, 1000, &twice, &listed));
        // Two names of the same user are fine.
        let alias = format!("{PASSWD}annie:x:1000:1000::/:/bin/sh\n");
        let both = GROUP.replace("ann:x:1000:", "ann:x:1000:ann,annie");
        assert!(is_only_mine(1000, 1000, &alias, &both));
    }

    #[test]
    fn another_users_main_group_is_not_private() {
        let same = PASSWD.replace("bob:x:1001:1001", "bob:x:1001:1000");
        assert!(!is_only_mine(1000, 1000, &same, GROUP));
        // Not the user's main group: bob's, or one ann is only a member of.
        assert!(!is_only_mine(1001, 1000, PASSWD, GROUP));
        let alone = GROUP.replace("ann,bob", "ann");
        assert!(!is_only_mine(100, 1000, PASSWD, &alone));
    }

    #[test]
    fn a_group_that_cant_be_looked_up_is_not_private() {
        // The user or the group isn't in the files.
        assert!(!is_only_mine(1000, 1000, "", GROUP));
        assert!(!is_only_mine(1000, 1000, PASSWD, ""));
        assert!(!is_only_mine(2000, 2000, PASSWD, GROUP));
        // A line that can't be read could be about this group.
        for line in ["carl:x:1002", "carl:x:1002:many:::", "+@staff"] {
            let odd = format!("{PASSWD}{line}\n");
            assert!(!is_only_mine(1000, 1000, &odd, GROUP), "{line}");
        }
        for line in ["team:x", "team:x:many:bob", "team:x:1000"] {
            let odd = format!("{GROUP}{line}\n");
            assert!(!is_only_mine(1000, 1000, PASSWD, &odd), "{line}");
        }
    }

    #[test]
    fn accounts_are_local_only_when_no_other_source_adds_any() {
        let ubuntu = "# Accounts\npasswd:  files systemd sss\ngroup:   files systemd sss\n\
                      hosts:   files mdns4_minimal [NOTFOUND=return] dns\n";
        assert!(accounts_are_local(ubuntu, &|_| true));
        // systemd or SSSD set up: one place in use is enough.
        for used in ["/etc/userdb", "/etc/sssd/sssd.conf", "/var/lib/sss/mc"] {
            let unused = |at: &Path| at != Path::new(used);
            assert!(!accounts_are_local(ubuntu, &unused), "{used}");
        }
        assert!(accounts_are_local("passwd: files\ngroup: files", &|_| {
            false
        }));
        let actions = "passwd: files [!SUCCESS=continue] systemd\n\
                       group: files[SUCCESS=merge]systemd\n  # group: ldap\n";
        assert!(accounts_are_local(actions, &|_| true));
        assert!(accounts_are_local("passwd files\ngroup : files", &|_| {
            false
        }));

        // A source ClueDiff doesn't know, for users, groups or memberships.
        for other in [
            "passwd: files ldap\ngroup: files",
            "passwd: files\ngroup: files winbind",
            "passwd: files\ngroup: files [SUCCESS=merge] ldap",
            "passwd: files\ngroup: files\ninitgroups: files nis",
            "passwd: compat\ngroup: compat",
            // Not a comment: glibc asks `#` and then ldap.
            "passwd: files\ngroup: files # ldap",
            // No colon, or a space before it: glibc reads these too.
            "passwd: files\ngroup: files\ninitgroups ldap",
            "passwd: files\ngroup: files\n  initgroups : ldap",
        ] {
            assert!(!accounts_are_local(other, &|_| true), "{other}");
        }
        // Not said where users or groups come from.
        for missing in ["", "passwd: files", "group: files"] {
            assert!(!accounts_are_local(missing, &|_| true), "{missing}");
        }
    }

    #[test]
    fn nothing_is_a_missing_place_or_an_empty_folder() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-accounts").unwrap();
        let folder = dir.path().join("conf.d");
        assert!(nothing_at(&folder));
        fs::create_dir(&folder).unwrap();
        assert!(nothing_at(&folder));
        let file = folder.join("company.conf");
        fs::write(&file, "").unwrap();
        assert!(!nothing_at(&folder));
        assert!(!nothing_at(&file));
        // Not a folder on the way: can't be told.
        assert!(!nothing_at(&file.join("more")));
    }
}
