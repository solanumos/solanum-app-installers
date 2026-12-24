use std::fs;
use std::path::{Path, PathBuf};

use solanum_common::paths;
use solanum_common::words::t;

use crate::change::{Key, Kind};
use crate::{flatpak, languages};

pub const TOOLBOX: &str = "/opt/jetbrains-toolbox";
pub const KIND: &str = "/usr/local/bin/kind";
pub const NVIM: &str = "/usr/local/bin/nvim";
pub const NVIM_AT: &str = "/opt/nvim-";
pub const STEAM: &str = "com.valvesoftware.Steam";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kit {
    pub kind: Kind,
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub vendors: &'static [&'static str],
    pub packages: &'static [&'static str],
    pub debs: &'static [&'static str],
    pub support: &'static [&'static str],
    pub flatpaks: &'static [&'static str],
    pub units: &'static [&'static str],
    pub circles: &'static [&'static str],
    pub yours: bool,
}

const NONE: Kit = Kit {
    kind: Kind::Tool,
    id: "",
    group: "",
    name: "",
    help: "",
    vendors: &[],
    packages: &[],
    debs: &[],
    support: &[],
    flatpaks: &[],
    units: &[],
    circles: &[],
    yours: false,
};

const fn language(id: &'static str, name: &'static str, help: &'static str) -> Kit {
    Kit {
        id,
        group: "Languages",
        name,
        help,
        vendors: &["mise"],
        support: &["mise"],
        yours: true,
        ..NONE
    }
}

pub const TOOLS: [Kit; 16] = [
    Kit {
        id: "docker",
        group: "Containers",
        name: "Docker",
        help: "Docker CE from Docker's own repository, with Compose and Buildx",
        vendors: &["docker-ce"],
        packages: &[
            "docker-ce",
            "docker-ce-cli",
            "containerd.io",
            "docker-buildx-plugin",
            "docker-compose-plugin",
        ],
        circles: &["docker"],
        ..NONE
    },
    Kit {
        id: "podman",
        group: "Containers",
        name: "Podman",
        help: "Containers with no service running as root, from Debian. It can answer to docker",
        packages: &["podman"],
        ..NONE
    },
    Kit {
        id: "kubernetes",
        group: "Containers",
        name: "Kubernetes",
        help: "kubectl, Helm, k9s and kind",
        vendors: &["kubernetes", "helm"],
        packages: &["kubectl", "helm"],
        debs: &["k9s"],
        ..NONE
    },
    Kit {
        id: "mise",
        group: "Languages",
        name: "mise",
        help: "Installs languages for you, and switches their versions by folder",
        vendors: &["mise"],
        packages: &["mise"],
        ..NONE
    },
    language(
        "mise-node",
        "Node.js LTS",
        "The long-term version, through mise",
    ),
    language("mise-python", "Python", "The newest version, through mise"),
    language("mise-java", "Java 25", "Temurin's build, through mise"),
    language(
        "mise-go",
        "Go, the newest",
        "The newest version, through mise",
    ),
    Kit {
        id: "rust",
        group: "Languages",
        name: "Rust",
        help: "rustup from Debian, with the stable toolchain",
        packages: &["rustup"],
        yours: true,
        ..NONE
    },
    Kit {
        id: "go",
        group: "Languages",
        name: "Go, Debian's",
        help: "Debian's own Go, updated with the system",
        packages: &["golang-go"],
        ..NONE
    },
    Kit {
        id: "python",
        group: "Languages",
        name: "pyenv",
        help: "Builds any version of Python, with the libraries it needs",
        packages: &["pyenv"],
        support: &[
            "build-essential",
            "libbz2-dev",
            "libffi-dev",
            "liblzma-dev",
            "libncurses-dev",
            "libreadline-dev",
            "libsqlite3-dev",
            "libssl-dev",
            "tk-dev",
            "xz-utils",
            "zlib1g-dev",
        ],
        ..NONE
    },
    Kit {
        id: "neovim",
        group: "Editors",
        name: "Neovim with LazyVim",
        help: "The newest Neovim, with LazyVim's config unless you have one of your own",
        support: &["build-essential", "git"],
        yours: true,
        ..NONE
    },
    Kit {
        id: "vscode",
        group: "Editors",
        name: "VS Code",
        help: "From Microsoft's own repository",
        vendors: &["vscode"],
        packages: &["code"],
        ..NONE
    },
    Kit {
        id: "vscodium",
        group: "Editors",
        name: "VSCodium",
        help: "VS Code without Microsoft's branding and telemetry",
        vendors: &["vscodium"],
        packages: &["codium"],
        ..NONE
    },
    Kit {
        id: "zed",
        group: "Editors",
        name: "Zed",
        help: "In your own folder, so it's yours alone",
        yours: true,
        ..NONE
    },
    Kit {
        id: "toolbox",
        group: "Editors",
        name: "JetBrains Toolbox",
        help: "Installs and updates IntelliJ IDEA, PyCharm and the rest",
        ..NONE
    },
];

pub const EXTRAS: [Kit; 5] = [
    Kit {
        kind: Kind::Extra,
        id: "gaming",
        name: "Gaming",
        help: "Steam from Flathub, with GameMode, MangoHud and game controllers",
        packages: &["gamemode", "mangohud", "steam-devices"],
        flatpaks: &[STEAM],
        ..NONE
    },
    Kit {
        kind: Kind::Extra,
        id: "printing",
        name: "Printing and scanning",
        help: "Finds printers and scanners on your network, with an app for each",
        packages: &[
            "cups",
            "cups-browsed",
            "avahi-daemon",
            "ipp-usb",
            "libnss-mdns",
            "sane-airscan",
            "sane-utils",
            "simple-scan",
            "system-config-printer",
        ],
        units: &[
            "cups.service",
            "cups-browsed.service",
            "avahi-daemon.service",
        ],
        circles: &["lpadmin", "scanner"],
        ..NONE
    },
    Kit {
        kind: Kind::Extra,
        id: "virtual",
        name: "Virtual machines",
        help: "QEMU, libvirt and Virtual Machine Manager",
        packages: &[
            "qemu-system-x86",
            "qemu-utils",
            "libvirt-daemon-system",
            "libvirt-clients",
            "virt-manager",
            "ovmf",
            "swtpm",
            "dnsmasq-base",
        ],
        units: &["libvirtd.service"],
        circles: &["libvirt", "kvm"],
        ..NONE
    },
    Kit {
        kind: Kind::Extra,
        id: "distrobox",
        name: "Distrobox",
        help: "Other Linux systems in boxes that share your home, on Podman",
        packages: &["distrobox"],
        support: &["podman"],
        ..NONE
    },
    Kit {
        kind: Kind::Extra,
        id: "openvpn",
        name: "OpenVPN",
        help: "Adds OpenVPN files to the network's VPNs",
        packages: &["network-manager-openvpn", "network-manager-openvpn-gnome"],
        ..NONE
    },
];

pub fn find(key: &Key) -> Option<&'static Kit> {
    TOOLS
        .iter()
        .chain(&EXTRAS)
        .find(|kit| kit.kind == key.kind && kit.id == key.id)
}

pub fn neovim() -> Option<PathBuf> {
    let target = fs::read_link(NVIM).ok()?;
    let ours = target.to_str()?.starts_with(NVIM_AT) && target.exists();
    ours.then_some(target)
}

pub fn zed() -> PathBuf {
    paths::home().join(".local/zed.app")
}

impl Kit {
    pub fn key(&self) -> Key {
        Key::new(self.kind, self.id)
    }

    pub fn title(&self) -> String {
        t(self.name, &[])
    }

    pub fn services(&self) -> Vec<&'static str> {
        let own = (self.id == "docker").then_some("docker");
        let units = self
            .units
            .iter()
            .map(|unit| unit.trim_end_matches(".service"));
        own.into_iter().chain(units).collect()
    }

    fn placed(&self) -> bool {
        match self.id {
            "neovim" => neovim().is_some(),
            "kubernetes" => Path::new(KIND).exists(),
            "toolbox" => Path::new(TOOLBOX).join("bin/jetbrains-toolbox").exists(),
            "zed" => zed().join("bin/zed").exists(),
            id => languages::find(id).is_none_or(|language| language.there()),
        }
    }

    pub fn there(&self, installed: &dyn Fn(&str) -> bool) -> bool {
        self.packages
            .iter()
            .chain(self.debs)
            .all(|name| installed(name))
            && self.flatpaks.iter().all(|id| flatpak::has(id))
            && self.placed()
    }
}
