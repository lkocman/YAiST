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

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
