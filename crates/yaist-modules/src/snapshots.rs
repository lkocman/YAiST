//! Snapper snapshots of the root filesystem: set up, list, compare, create,
//! delete and roll back. Snapper only lets configured users read snapshots,
//! so everything goes through yaist-helper. Before any of it, whether
//! snapper is there at all is checked without root (see
//! [`yaist_core::snapshot`]): a system without it gets told how to set it
//! up instead of a password prompt and a snapper error.

use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use yaist_core::shell_quote as sq;
use yaist_core::snapshot::{self, Readiness};
use yaist_core::{validate, ActionSpec, Context, ModuleSpec, Output, Param, Registry, Risk, Table};

use crate::helper;

const NUMBER: Param = Param::text("number", "Snapshot number, as listed").check(validate::snapshot_number);

const LIST: ActionSpec = ActionSpec {
    id: "snapshots.list",
    title: "List snapshots",
    description: "List snapper snapshots of the root filesystem, newest first.",
    risk: Risk::Read,
    params: &[],
};

const SET_UP: ActionSpec = ActionSpec {
    id: "snapshots.set_up",
    title: "Set up snapshots",
    description: "Turn on snapper snapshots of the root filesystem (btrfs only): installs snapper, its zypper plugin (a snapshot before and after every software change) and, with GRUB, the plugin that lists snapshots in the boot menu, then creates snapper's configuration for /. Skips what is already in place. Do this before a system upgrade, so it can be rolled back.",
    risk: Risk::Change,
    params: &[],
};

const CHANGES: ActionSpec = ActionSpec {
    id: "snapshots.changes",
    title: "Changes since",
    description: "Show which files changed between a snapshot and the running system.",
    risk: Risk::Read,
    params: &[NUMBER],
};

const CREATE: ActionSpec = ActionSpec {
    id: "snapshots.create",
    title: "Create snapshot",
    description: "Take a snapshot of the root filesystem now, e.g. before risky changes.",
    risk: Risk::Change,
    params: &[Param::text("description", "What the snapshot is for").check(validate::description)],
};

pub const SPACE: ActionSpec = ActionSpec {
    id: "snapshots.space",
    title: "Snapshot space",
    description: "Show how much disk space the snapshots take: each snapshot with the space only it holds (what deleting it frees), largest first, and all of them together (what deleting every snapshot would free), next to the disk's size and free space. Needs btrfs quotas (snapper setup-quota); slower than the list. Reads only; each row offers Delete.",
    risk: Risk::Read,
    params: &[],
};

const DELETE: ActionSpec = ActionSpec {
    id: "snapshots.delete",
    title: "Delete",
    description: "Delete a snapshot. It can no longer be rolled back to.",
    risk: Risk::Dangerous,
    params: &[NUMBER],
};

const ROLLBACK: ActionSpec = ActionSpec {
    id: "snapshots.rollback",
    title: "Roll back",
    description:
        "Make a snapshot the system that boots next (snapper rollback). Takes effect after a reboot; the current state stays available as a snapshot. To undo a big change (\"undo Packman\", \"go back to before the upgrade\"), list the snapshots first and roll back to the newest one described \"before …\" that change, e.g. \"before Packman codecs\".",
    risk: Risk::Dangerous,
    params: &[NUMBER],
};

/// Refuses early, as the user and without a password prompt, when snapper
/// isn't there to run.
fn usable() -> Result<()> {
    match snapshot::snapper_unusable() {
        Some(why) => Err(anyhow!(why)),
        None => Ok(()),
    }
}

pub fn register(reg: &mut Registry) {
    reg.module(ModuleSpec {
        id: "snapshots",
        title: "Snapshots",
        tagline: "Snapper: compare and roll back",
        overview: LIST.id,
        row_actions: &[CHANGES.id, ROLLBACK.id, DELETE.id],
        overview_needs_admin: true,
    });

    reg.action(LIST, |ctx, _| async move { list(&ctx).await });
    reg.action(SPACE, |ctx, _| async move { space(&ctx).await });
    reg.shell(SPACE.id, |_, _| {
        vec![
            "sudo snapper list   # the Used Space column needs btrfs quotas".into(),
            "sudo btrfs qgroup show /   # 1/0: all snapshots together".into(),
            "df -h /".into(),
        ]
    });

    reg.action(SET_UP, |ctx, _| async move {
        match Readiness::detect(ctx.distro.transactional) {
            Readiness::Transactional => return Ok(Output::Done("This immutable system already makes every change in a new snapshot".into())),
            Readiness::Unavailable(fs) => {
                bail!("snapshots can't be set up here: the root filesystem is {fs}, not btrfs. Keep a backup of your data instead, above all before upgrades")
            }
            Readiness::Ready | Readiness::CanSetUp { .. } => {}
        }
        helper::run(&ctx, &["snapshots-setup"]).await?;
        Ok(Output::Done("Snapshots are set up: snapper takes one before and after every software change, and YAiST one before upgrades".into()))
    });
    // Set up already: nothing to install, nothing to configure.
    reg.already_done(SET_UP.id, |ctx, _| async move {
        match Readiness::detect(ctx.distro.transactional) {
            Readiness::Ready => Some("snapshots are already set up (snapper has a configuration for the root filesystem)".into()),
            Readiness::Transactional => Some("this immutable system already makes every change in a new snapshot".into()),
            _ => None,
        }
    });

    reg.action(CHANGES, |ctx, args| async move {
        usable()?;
        let n = args.str("number");
        let out = helper::run(&ctx, &["snapper-status", n]).await?;
        let lines: Vec<&str> = out.lines().filter(|l| !l.starts_with("==>")).collect();
        if lines.is_empty() {
            return Ok(Output::Text(format!("No files changed since snapshot {n}")));
        }
        let mut text = format!("{} files changed since snapshot {n} (c = content, + = added, - = removed):\n", lines.len());
        text.push_str(&lines.iter().take(200).copied().collect::<Vec<_>>().join("\n"));
        if lines.len() > 200 {
            text.push_str(&format!("\n… {} more", lines.len() - 200));
        }
        Ok(Output::Text(text))
    });

    reg.action(CREATE, |ctx, args| async move {
        usable()?;
        let out = helper::run(&ctx, &["snapper-create", args.str("description")]).await?;
        let number = out.lines().rev().find(|l| l.trim().parse::<u32>().is_ok()).unwrap_or("?").trim().to_owned();
        Ok(Output::Done(format!("Created snapshot {number}")))
    });

    reg.action(DELETE, |ctx, args| async move {
        usable()?;
        helper::run(&ctx, &["snapper-delete", args.str("number")]).await?;
        Ok(Output::Done(format!("Deleted snapshot {}", args.str("number"))))
    });

    reg.action(ROLLBACK, |ctx, args| async move {
        usable()?;
        helper::run(&ctx, &["snapper-rollback", args.str("number")]).await?;
        Ok(Output::Done(format!("Rolled back to snapshot {}; reboot to boot into it", args.str("number"))))
    });

    reg.shell(LIST.id, |_, _| vec!["sudo snapper list".into()]);
    reg.shell(SET_UP.id, |_, _| set_up_shell());
    reg.shell(CHANGES.id, |a, _| vec![format!("sudo snapper status {}..0", a.str("number"))]);
    reg.shell(CREATE.id, |a, _| vec![format!("sudo snapper create --description {}", sq(a.str("description")))]);
    reg.shell(DELETE.id, |a, _| vec![format!("sudo snapper delete {}", a.str("number"))]);
    reg.shell(ROLLBACK.id, |a, d| {
        if d.transactional {
            vec![format!("sudo transactional-update rollback {}", a.str("number")), "sudo reboot".into()]
        } else {
            vec![format!("sudo snapper rollback {}", a.str("number")), "sudo reboot".into()]
        }
    });
}

/// Setting snapshots up by hand: the packages not installed yet, then the
/// root configuration unless there is one. The same on every machine (the
/// handbook shows it), so the boot loader is a comment.
fn set_up_shell() -> Vec<String> {
    vec![
        format!("rpm -q {}   # which of these are installed already", snapshot::setup_packages("grub2").join(" ")),
        "grep LOADER_TYPE /etc/sysconfig/bootloader   # grub2-snapper-plugin only for grub2 or grub2-efi".into(),
        "sudo zypper install <the ones that are not>".into(),
        format!("test -e {} || sudo snapper -c root create-config /", snapshot::ROOT_CONFIG),
        "sudo snapper list".into(),
    ]
}

async fn list(ctx: &Context) -> Result<Output> {
    // Not set up: say so, instead of asking for a password only to fail.
    if let Some(why) = snapshot::snapper_unusable() {
        return Ok(Output::Text(format!("{}.", capitalised(&why))));
    }
    let out = helper::run(ctx, &["snapper-list"]).await?;
    let json = out.find('{').map(|i| &out[i..]).ok_or_else(|| anyhow!("snapper returned no data"))?;
    let v: Value = serde_json::from_str(json).map_err(|e| anyhow!("reading snapper's output: {e}"))?;
    let mut t = Table::new(&[
        ("number", "#"),
        ("type", "Type"),
        ("date", "Date"),
        ("description", "Description"),
        ("state", "State"),
        ("cleanup", "Cleanup"),
    ]);
    let snaps = v.get("root").and_then(Value::as_array).cloned().unwrap_or_default();
    for s in snaps.iter().rev() {
        let n = s["number"].as_u64().unwrap_or(0);
        if n == 0 {
            continue;
        }
        let text = |k: &str| s[k].as_str().unwrap_or("").to_owned();
        let mut state = Vec::new();
        if s["active"].as_bool() == Some(true) {
            state.push("running");
        }
        if s["default"].as_bool() == Some(true) {
            state.push("next boot");
        }
        let description = match s["pre-number"].as_u64() {
            Some(pre) => format!("{} (after {pre})", text("description")).trim().to_owned(),
            None => text("description"),
        };
        t.push(vec![n.to_string(), text("type"), text("date"), description, state.join(", "), text("cleanup")]);
    }
    Ok(Output::Table(t))
}

/// "1.5 GiB": sizes as people read them.
fn human(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < units.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", units[u])
    }
}

/// The exclusive size of btrfs quota group 1/0, which snapper puts every
/// snapshot in: what deleting all of them frees. From `btrfs qgroup show
/// --raw` (columns: qgroupid, referenced, exclusive[, path]).
fn all_snapshots_exclusive(qgroups: &str) -> Option<u64> {
    qgroups.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.first() == Some(&"1/0")).then(|| f.get(2)?.parse().ok()).flatten()
    })
}

/// (number, date, description, space it alone holds) from `snapper
/// --jsonout list` with used space; None for space when quotas are off.
fn snapshot_space(v: &Value) -> Vec<(u64, String, String, Option<u64>)> {
    v.get("root")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let n = s["number"].as_u64().filter(|n| *n != 0)?;
                    let text = |k: &str| s[k].as_str().unwrap_or("").to_owned();
                    Some((n, text("date"), text("description"), s["used-space"].as_u64()))
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn space(ctx: &Context) -> Result<Output> {
    if let Some(why) = snapshot::snapper_unusable() {
        return Ok(Output::Text(format!("{}.", capitalised(&why))));
    }
    let out = helper::run(ctx, &["snapper-space"]).await?;
    let json = out.find('{').map(|i| &out[i..]).ok_or_else(|| anyhow!("snapper returned no data"))?;
    let v: Value = serde_json::from_str(json).map_err(|e| anyhow!("reading snapper's output: {e}"))?;
    let mut snaps = snapshot_space(&v);
    if snaps.is_empty() {
        return Ok(Output::Text("There are no snapshots, so they take no space.".into()));
    }
    if snaps.iter().all(|s| s.3.is_none()) {
        return Ok(Output::Text(
            "snapper can't tell how much space each snapshot holds: btrfs quotas are off. `sudo snapper setup-quota` turns them on (they make btrfs a little slower, and snapper then also cleans up by space).".into(),
        ));
    }
    snaps.sort_by_key(|s| std::cmp::Reverse(s.3.unwrap_or(0)));
    let all = helper::run(ctx, &["btrfs-qgroups"]).await.ok().as_deref().and_then(all_snapshots_exclusive);
    let disk = ctx.run(&["/usr/bin/df", "-B1", "--output=size,avail", "/"]).await.unwrap_or_default();
    let nums: Vec<u64> = disk.lines().nth(1).map(|l| l.split_whitespace().filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    // Space before the rest: it's what this is about, and a narrow
    // conversation column cuts the columns on the right.
    let mut t = Table::new(&[("number", "#"), ("space", "Space it holds"), ("description", "Description"), ("date", "Date")]).essential(&[
        "number",
        "space",
        "description",
    ]);
    // First the whole: what all of them hold together (more than the sum
    // of the rows: space shared by several snapshots belongs to none alone).
    let whole = match (all, nums.as_slice()) {
        (Some(a), [size, avail, ..]) => format!("{} (disk: {}, {} free)", human(a), human(*size), human(*avail)),
        (Some(a), _) => human(a),
        (None, [size, avail, ..]) => format!("? (disk: {}, {} free)", human(*size), human(*avail)),
        _ => "?".into(),
    };
    t.push(vec![String::new(), whole, format!("All {} snapshots together: deleting them all frees this", snaps.len()), String::new()]);
    for (n, date, description, used) in snaps {
        t.push(vec![n.to_string(), used.map(human).unwrap_or_else(|| "?".into()), description, date]);
    }
    Ok(Output::Table(t))
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn space_per_snapshot_and_all_together() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"root":[
            {"number":0,"date":"","description":"current","used-space":0},
            {"number":12,"date":"2026-11-30 10:00:00","description":"before update","used-space":1610612736},
            {"number":13,"date":"2026-12-01 10:00:00","description":"after update","used-space":52428800}]}"#,
        )
        .unwrap();
        let s = super::snapshot_space(&v);
        assert_eq!(s.len(), 2, "snapshot 0 is the running system, not a snapshot");
        assert_eq!(s[0].3, Some(1_610_612_736));
        assert_eq!(super::human(1_610_612_736), "1.5 GiB");
        let qgroups = "Qgroupid    Referenced    Exclusive   Path\n--------    ----------    ---------   ----\n0/5         16384         16384       <toplevel>\n1/0         9876543210    4294967296  <0 member qgroups>\n";
        assert_eq!(super::all_snapshots_exclusive(qgroups), Some(4_294_967_296));
        // Older btrfs-progs: no path column.
        assert_eq!(super::all_snapshots_exclusive("qgroupid rfer excl\n1/0 100 42\n"), Some(42));
        // Quotas off: no used-space at all.
        let off: serde_json::Value = serde_json::from_str(r#"{"root":[{"number":5,"date":"","description":"x"}]}"#).unwrap();
        assert_eq!(super::snapshot_space(&off)[0].3, None);
    }
}
