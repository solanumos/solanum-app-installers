use solanum_common::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Apps,
    Installed,
    Debian,
    Flathub,
    Packages,
    Tools,
    Extras,
    Web,
    Running,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Apps,
        Page::Debian,
        Page::Flathub,
        Page::Packages,
        Page::Tools,
        Page::Extras,
        Page::Installed,
        Page::Web,
        Page::Running,
    ];

    pub fn group(self) -> String {
        let group = match self {
            Page::Installed | Page::Web | Page::Running => "Yours",
            _ => "Find",
        };
        t(group, &[])
    }

    pub fn id(self) -> &'static str {
        match self {
            Page::Apps => "apps",
            Page::Installed => "installed",
            Page::Debian => "debian",
            Page::Flathub => "flathub",
            Page::Packages => "packages",
            Page::Tools => "tools",
            Page::Extras => "extras",
            Page::Web => "web",
            Page::Running => "running",
        }
    }

    pub fn named(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.id() == id)
    }

    pub fn label(self) -> String {
        let label = match self {
            Page::Apps => "Apps",
            Page::Installed => "Installed",
            Page::Debian => "Debian apps",
            Page::Flathub => "Flathub",
            Page::Packages => "Debian packages",
            Page::Tools => "Dev tools",
            Page::Extras => "Extras",
            Page::Web => "Web apps",
            Page::Running => "Running",
        };
        t(label, &[])
    }

    pub fn help(self) -> String {
        let help = match self {
            Page::Apps => "Solanum's own picks, by kind.",
            Page::Installed => {
                "Every app you have, from Solanum's picks, Debian and Flathub, with the space it takes."
            }
            Page::Debian => "Debian's desktop apps, by kind.",
            Page::Flathub => {
                "Apps from their makers, each packed with what it needs and kept apart from the system."
            }
            Page::Packages => "Every package Debian has, with its one-line description.",
            Page::Tools => {
                "Containers, languages, editors and databases, each set up whole and ready to use."
            }
            Page::Extras => {
                "Larger parts of the system you can add: gaming, printing, virtual machines and more."
            }
            Page::Web => "Websites that open in a window of their own, from the launcher.",
            Page::Running => "What is being installed or removed now, and how it went before.",
        };
        t(help, &[])
    }
}
