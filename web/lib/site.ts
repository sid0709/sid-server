// What the whole site shares: its address, its sections and its download files.

export const SITE_URL = "https://helpmesid.com";
export const SITE_NAME = "Sid";
export const DOWNLOADS = {
  mac: "/downloads/SID-macos-arm64.dmg",
  windows: "/downloads/SID-windows-x86_64-setup.exe",
};

export const SECTIONS: { href: string; name: string }[] = [
  { href: "/showcase/", name: "Showcase" },
  { href: "/benchmarks/", name: "Benchmarks" },
  { href: "/compare/", name: "Compare" },
  { href: "/journal/", name: "Journal" },
  { href: "/security/", name: "Privacy" },
  { href: "/developers/", name: "Developers" },
];
