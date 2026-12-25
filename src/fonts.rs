//! Which fonts the interface is written in.

use crate::config::Config;
use gpui::{Global, SharedString};
use std::process::Command;

/// These lead to whatever font the system uses for them.
const OF_SYSTEM: [&str; 2] = ["monospace", "sans-serif"];

/// The families for `Family::Mono` and `Family::Sans`.
pub struct Fonts {
    pub mono: SharedString,
    pub sans: SharedString,
}

impl Global for Fonts {}

impl Fonts {
    pub fn of(config: &Config) -> Self {
        let [mono, sans] = [&config.font_mono, &config.font_sans].map(|name| nearest(name).unwrap_or(name.clone()));
        Self { mono: mono.into(), sans: sans.into() }
    }
}

/// Whether the config may name it. Where the system cannot be asked, any name may be right.
pub fn is_there(name: &str) -> bool {
    OF_SYSTEM.contains(&name) || nearest(name).is_none_or(|found| found.to_lowercase() == name.to_lowercase())
}

/// What the system has for a name, which is another font when it has none of this name.
fn nearest(name: &str) -> Option<String> {
    // These signs would end the name.
    let name =
        ['\\', '-', ':', ','].iter().fold(name.to_owned(), |name, sign| name.replace(*sign, &format!("\\{sign}")));
    let found = Command::new("fc-match").args(["-f", "%{family[0]}", &name]).output().ok()?;
    String::from_utf8(found.stdout).ok().filter(|family| found.status.success() && !family.is_empty())
}
