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
            Page::Apps => "Solanum's picks",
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
            Page::Apps => {
                "Apps that fit in, from Debian, from Flathub or straight from their makers"
            }
            Page::Installed => "Every app you have, with the space it takes",
            Page::Debian => "Every desktop app in Debian, by kind",
            Page::Flathub => {
                "Apps from their makers, each packed with what it needs and kept apart from the system"
            }
            Page::Packages => {
                "Everything Debian has, including tools and libraries without a window"
            }
            Page::Tools => "Containers, languages, editors and databases, each set up whole",
            Page::Extras => {
                "Larger parts of the system: gaming, printing, virtual machines and more"
            }
            Page::Web => "Websites as apps: a window of their own, and a place in the launcher",
            Page::Running => "What's being installed or removed now, and how it went before",
        };
        t(help, &[])
    }
}
