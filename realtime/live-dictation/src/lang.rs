//! The language of the interface: English, or Russian if the user switches to it. Both texts
//! stand side by side where they are used, so that neither can be forgotten.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interface {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "ru")]
    Russian,
}

static RUSSIAN: AtomicBool = AtomicBool::new(false);

/// Texts made from now on are in this language.
pub fn set(interface: Interface) {
    RUSSIAN.store(interface == Interface::Russian, Ordering::Relaxed);
}

pub fn russian() -> bool {
    RUSSIAN.load(Ordering::Relaxed)
}

/// The one of the two texts to show.
pub fn tr<T>(english: T, russian: T) -> T {
    if self::russian() { russian } else { english }
}

/// A number written the way the language does: Russian has a comma for the point.
pub fn decimal(text: String) -> String {
    if russian() {
        text.replace('.', ",")
    } else {
        text
    }
}

/// `format!` with an English and a Russian text; the arguments serve both.
#[macro_export]
macro_rules! trf {
    ($english:literal, $russian:literal $($arguments:tt)*) => {
        if $crate::lang::russian() {
            format!($russian $($arguments)*)
        } else {
            format!($english $($arguments)*)
        }
    };
}
