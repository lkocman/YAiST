//! The bit of systemd other modules need: enabling, stopping (gently or at
//! once) and masking a unit over D-Bus.
//! systemd checks polkit itself, so this asks for authentication through
//! the desktop's polkit agent.

use anyhow::Result;
use yaist_core::Context;
use zbus::OwnedObjectPath;

const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";

/// Enables a unit at boot (`systemctl enable [--now]`).
pub(crate) async fn enable(ctx: &Context, unit: &str, now: bool) -> Result<()> {
    ctx.call::<_, (bool, Vec<(String, String, String)>)>(SYSTEMD, SYSTEMD_PATH, MANAGER, "EnableUnitFiles", &(vec![unit], false, false), true)
        .await?;
    ctx.call::<_, ()>(SYSTEMD, SYSTEMD_PATH, MANAGER, "Reload", &(), true).await?;
    if now {
        ctx.call::<_, OwnedObjectPath>(SYSTEMD, SYSTEMD_PATH, MANAGER, "StartUnit", &(unit, "replace"), true).await?;
    }
    Ok(())
}

/// Disables a unit at boot (`systemctl disable [--now]`).
pub(crate) async fn disable(ctx: &Context, unit: &str, now: bool) -> Result<()> {
    ctx.call::<_, Vec<(String, String, String)>>(SYSTEMD, SYSTEMD_PATH, MANAGER, "DisableUnitFiles", &(vec![unit], false), true).await?;
    ctx.call::<_, ()>(SYSTEMD, SYSTEMD_PATH, MANAGER, "Reload", &(), true).await?;
    if now {
        stop(ctx, unit).await?;
    }
    Ok(())
}

/// Stops a unit now (`systemctl stop`).
pub(crate) async fn stop(ctx: &Context, unit: &str) -> Result<()> {
    ctx.call::<_, OwnedObjectPath>(SYSTEMD, SYSTEMD_PATH, MANAGER, "StopUnit", &(unit, "replace"), true).await?;
    Ok(())
}

/// Restarts everything above the kernel (`systemctl soft-reboot`): starts
/// soft-reboot.target the way systemctl does.
pub(crate) async fn soft_reboot(ctx: &Context) -> Result<()> {
    ctx.call::<_, OwnedObjectPath>(SYSTEMD, SYSTEMD_PATH, MANAGER, "StartUnit", &("soft-reboot.target", "replace-irreversibly"), true).await?;
    Ok(())
}

/// Stops a unit at once, without waiting for it to finish its work: masks
/// it first (nothing starts it again, D-Bus activation included), asks it
/// to quit (SIGTERM), and after `grace` kills what's left (SIGKILL), then
/// lets systemd tidy up. For services that otherwise make the user wait,
/// like PackageKit finishing a refresh.
pub(crate) async fn stop_now(ctx: &Context, unit: &str, grace: std::time::Duration) -> Result<()> {
    mask(ctx, unit).await?;
    // Not running is fine: there is nothing to signal then.
    if kill(ctx, unit, SIGTERM).await.is_ok() {
        tokio::time::sleep(grace).await;
        let _ = kill(ctx, unit, SIGKILL).await;
    }
    stop(ctx, unit).await
}

const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

/// Sends `signal` to all of a unit's processes (`systemctl kill -s`).
async fn kill(ctx: &Context, unit: &str, signal: i32) -> Result<()> {
    ctx.call::<_, ()>(SYSTEMD, SYSTEMD_PATH, MANAGER, "KillUnit", &(unit, "all", signal), true).await?;
    Ok(())
}

/// Masks a unit (`systemctl mask`): nothing can start it, D-Bus activation
/// included, until it is unmasked.
pub(crate) async fn mask(ctx: &Context, unit: &str) -> Result<()> {
    ctx.call::<_, Vec<(String, String, String)>>(SYSTEMD, SYSTEMD_PATH, MANAGER, "MaskUnitFiles", &(vec![unit], false, true), true).await?;
    ctx.call::<_, ()>(SYSTEMD, SYSTEMD_PATH, MANAGER, "Reload", &(), true).await?;
    Ok(())
}

/// Undoes [`mask`] (`systemctl unmask`).
pub(crate) async fn unmask(ctx: &Context, unit: &str) -> Result<()> {
    ctx.call::<_, Vec<(String, String, String)>>(SYSTEMD, SYSTEMD_PATH, MANAGER, "UnmaskUnitFiles", &(vec![unit], false), true).await?;
    ctx.call::<_, ()>(SYSTEMD, SYSTEMD_PATH, MANAGER, "Reload", &(), true).await?;
    Ok(())
}

/// The unit file's state (`systemctl is-enabled`): enabled, static,
/// masked…; an error when there is no such unit.
pub(crate) async fn file_state(ctx: &Context, unit: &str) -> Result<String> {
    ctx.call::<_, String>(SYSTEMD, SYSTEMD_PATH, MANAGER, "GetUnitFileState", &(unit,), false).await
}
