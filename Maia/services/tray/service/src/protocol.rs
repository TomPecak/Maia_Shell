//! The two names of the protocol.
//!
//! The specification of StatusNotifierItem was written at freedesktop.org with the names
//! `org.freedesktop.StatusNotifier*`; KDE implemented it as `org.kde.StatusNotifier*`, and that is
//! what nearly every application uses (Qt, KDE, libappindicator, Electron, Chromium). Some
//! libraries (several Go and Rust ones, a few Electron applications) speak the freedesktop.org
//! names. The interfaces are the same apart from their names, so the service serves its watcher
//! under both and reads an item through whichever interface it has.
//!
//! The bus name of an item says nothing about its interface: Claude registers
//! `org.freedesktop.StatusNotifierItem-<pid>-1` and serves `org.kde.StatusNotifierItem`.

/// Which names an object uses
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Flavor {
    #[default]
    Kde,
    Freedesktop,
}

impl Flavor {
    /// Both, KDE's first: the one to try first for an item of unknown interface
    pub const ALL: [Flavor; 2] = [Flavor::Kde, Flavor::Freedesktop];

    /// The interface of an item
    pub fn item_interface(self) -> &'static str {
        match self {
            Flavor::Kde => "org.kde.StatusNotifierItem",
            Flavor::Freedesktop => "org.freedesktop.StatusNotifierItem",
        }
    }

    /// The bus name of the watcher, which is also the name of its interface
    pub fn watcher_name(self) -> &'static str {
        match self {
            Flavor::Kde => "org.kde.StatusNotifierWatcher",
            Flavor::Freedesktop => "org.freedesktop.StatusNotifierWatcher",
        }
    }

    /// The bus name of this process as a host
    pub fn host_name(self) -> String {
        let prefix = match self {
            Flavor::Kde => "org.kde.StatusNotifierHost",
            Flavor::Freedesktop => "org.freedesktop.StatusNotifierHost",
        };
        format!("{prefix}-{}", std::process::id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_both() {
        assert_eq!(Flavor::default(), Flavor::Kde);
        assert_eq!(Flavor::Kde.item_interface(), "org.kde.StatusNotifierItem");
        assert_eq!(Flavor::Freedesktop.watcher_name(), "org.freedesktop.StatusNotifierWatcher");
        assert!(Flavor::Freedesktop.host_name().starts_with("org.freedesktop.StatusNotifierHost-"));
    }
}
