//! The system modules. Each registers a [`yaist_core::ModuleSpec`] and its
//! actions; clients never call these directly, only through the registry.

mod assistant;
mod boot;
mod cockpit;
pub mod community;
mod containers;
mod firewall;
mod flatpak;
mod graphics;
pub mod handbook;
mod helper;
pub mod knowledge;
mod media;
pub mod mirrors;
// Network (NetworkManager)
mod network;
pub mod packagekit;
mod packages;
mod printers;
pub mod release_notes;
pub mod report;
mod repos;
pub mod selinux;
mod snapshots;
mod softreboot;
mod system;
mod systemd;
mod troubleshoot;
mod upgrade;
mod users;
mod vendors;
mod zypper;

pub use assistant::below_minimum;
pub use packages::{update_counts, update_preview, PendingUpdate, UpdateCounts, UpdatePreview};
pub use upgrade::{latest_release, LatestRelease};
use yaist_core::{ModuleSpec, Registry};

/// All modules, in sidebar order.
pub fn registry() -> Registry {
    let mut reg = Registry::default();
    // The start screen; clients draw it themselves around the system overview.
    reg.module(ModuleSpec {
        id: "welcome",
        title: "Welcome",
        tagline: "Start here",
        overview: "system.overview",
        row_actions: &[],
        overview_needs_admin: false,
    });
    // The rest follows what people ask about most on forums.opensuse.org
    // (docs/forums/README.md): fixing problems (and what fixed them for others) and updates first, then
    // hardware, security and the system itself; Community last.
    // Get involved first: openSUSE is its people.
    community::register(&mut reg);
    troubleshoot::register(&mut reg);
    knowledge::register(&mut reg);
    packages::register(&mut reg);
    packagekit::register(&mut reg);
    vendors::register(&mut reg);
    repos::register(&mut reg);
    upgrade::register(&mut reg);
    release_notes::register(&mut reg);
    graphics::register(&mut reg);
    boot::register(&mut reg);
    softreboot::register(&mut reg);
    snapshots::register(&mut reg);
    // Network (NetworkManager)
    network::register(&mut reg);
    printers::register(&mut reg);
    media::register(&mut reg);
    users::register(&mut reg);
    firewall::register(&mut reg);
    selinux::register(&mut reg);
    system::register(&mut reg);
    containers::register(&mut reg);
    cockpit::register(&mut reg);
    assistant::register(&mut reg);
    report::register(&mut reg);
    reg
}
