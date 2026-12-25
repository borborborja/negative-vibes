//! A profile is a snapshot for one capture. A saved profile is copied on
//! assignment, so editing one gesture never changes the other three.
use std::collections::BTreeMap;

use nv_acquire::event::{ButtonPress, ScanButton};
use nv_film::{FilmKind, FilmProfile};
use nv_process::ImageType;
use serde::{Deserialize, Serialize};

pub const WINDOWS: [u32; 4] = [350, 500, 700, 900];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot(pub ScanButton, pub ButtonPress);

impl Slot {
    pub const ALL: [Slot; 4] = [
        Self(ScanButton::Scan, ButtonPress::Single),
        Self(ScanButton::Scan, ButtonPress::Double),
        Self(ScanButton::IntelliScan, ButtonPress::Single),
        Self(ScanButton::IntelliScan, ButtonPress::Double),
    ];

    pub fn index(self) -> usize {
        usize::from(self.0 == ScanButton::IntelliScan) * 2 + usize::from(self.1 == ButtonPress::Double)
    }

    pub fn initial(self) -> ButtonProfile {
        use ButtonPress::*;
        use ScanButton::*;
        let base = ButtonProfile::default();
        match self {
            Self(Scan, Single) => base,
            Self(Scan, Double) => ButtonProfile { action: Action::Preview, ..base },
            Self(IntelliScan, Single) => ButtonProfile { custom: true, film: Some(ImageType::ColourNegative), ..base },
            Self(IntelliScan, Double) => ButtonProfile { custom: true, film: Some(ImageType::BwNegative), infrared: false, ..base },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    Scan,
    Preview,
    Raw,
    #[serde(other)]
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ButtonProfile {
    pub action: Action,
    pub custom: bool,
    /// Zero follows the current roll (or the global preview resolution).
    pub dpi: u32,
    pub film: Option<ImageType>,
    /// Empty selects the generic emulsion for the chosen film type.
    pub stock: String,
    pub infrared: bool,
    pub samples: u8,
    pub long_exposure: Option<f32>,
}

impl Default for ButtonProfile {
    fn default() -> Self {
        Self { action: Action::Scan, custom: false, dpi: 0, film: None, stock: String::new(), infrared: true, samples: 1, long_exposure: None }
    }
}

impl ButtonProfile {
    pub fn matches(film: ImageType, stock: &FilmProfile) -> bool {
        match film {
            ImageType::ColourNegative => stock.kind == FilmKind::ColourNegative,
            ImageType::BwNegative => stock.kind == FilmKind::BwNegative,
            ImageType::Positive => matches!(stock.kind, FilmKind::ColourReversal | FilmKind::BwReversal),
            ImageType::Kodachrome => stock.kind == FilmKind::ColourReversal,
        }
    }

    pub fn film_override(&self, profiles: &[FilmProfile]) -> Option<(ImageType, String)> {
        let film = self.film.filter(|_| self.custom)?;
        let stock = profiles.iter().find(|p| p.id == self.stock && Self::matches(film, p));
        let id = stock.map(|p| p.id.clone()).unwrap_or_else(|| match film {
            ImageType::ColourNegative => FilmProfile::generic_colour_negative().id,
            ImageType::BwNegative => FilmProfile::generic_bw().id,
            ImageType::Positive | ImageType::Kodachrome => FilmProfile::generic_positive().id,
        });
        Some((film, id))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ButtonSettings {
    pub enabled: bool,
    pub double_ms: u32,
    pub profiles: [ButtonProfile; 4],
    pub saved: BTreeMap<String, ButtonProfile>,
}

impl Default for ButtonSettings {
    fn default() -> Self {
        Self { enabled: true, double_ms: 500, profiles: Slot::ALL.map(Slot::initial), saved: BTreeMap::new() }
    }
}

/// If only the panel data is incompatible, keep the rest of the user's
/// preferences and leave the scanner disarmed until they enable it.
pub fn read<'de, D: serde::Deserializer<'de>>(input: D) -> Result<ButtonSettings, D::Error> {
    let value = serde_json::Value::deserialize(input)?;
    Ok(serde_json::from_value(value).unwrap_or_else(|_| ButtonSettings { enabled: false, ..Default::default() }))
}

impl ButtonSettings {
    pub fn normalise(&mut self) {
        if !WINDOWS.contains(&self.double_ms) {
            self.double_ms = 500;
        }
        for p in self.profiles.iter_mut().chain(self.saved.values_mut()) {
            p.dpi = p.dpi.min(19200);
            p.samples = p.samples.clamp(1, 8);
            p.long_exposure = p.long_exposure.filter(|n| n.is_finite()).map(|n| n.clamp(1.5, 4.0));
            if p.film.is_some_and(|film| !film.supports_infrared()) {
                p.infrared = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;

    #[test]
    fn old_preferences_get_four_independent_defaults() {
        let p: Prefs = serde_json::from_str(r#"{"scan_dpi":3600}"#).unwrap();
        assert_eq!(p.scan_dpi, 3600);
        let b = p.buttons;
        assert!(b.enabled);
        assert_eq!(b.double_ms, 500);
        for (i, slot) in Slot::ALL.into_iter().enumerate() {
            assert_eq!(slot.index(), i);
        }
        let [quick, preview, colour, bw] = b.profiles;
        assert_eq!(quick.action, Action::Scan);
        assert!(!quick.custom);
        assert_eq!(preview.action, Action::Preview);
        assert!(colour.infrared && !bw.infrared);
        assert_eq!(colour.film_override(&[]), Some((ImageType::ColourNegative, "generic-colour-negative".into())));
        assert_eq!(bw.film_override(&[]), Some((ImageType::BwNegative, "generic-bw-negative".into())));
    }

    #[test]
    fn malformed_bindings_leave_other_preferences_and_disarm_the_panel() {
        let p: Prefs = serde_json::from_str(r#"{"language":"es","scan_dpi":3600,"buttons":{"profiles":[null]}}"#).unwrap();
        assert_eq!(p.language, "es");
        assert_eq!(p.scan_dpi, 3600);
        assert!(!p.buttons.enabled);
    }

    #[test]
    fn profiles_survive_changes_without_sharing_overrides() {
        let mut p = Prefs::default();
        let b = &mut p.buttons;
        b.double_ms = 700;
        b.profiles[3].stock = "kodak-tmax-400".into();
        b.saved.insert("T-MAX".into(), b.profiles[3].clone());
        b.profiles[0] = b.saved["T-MAX"].clone();
        b.profiles[0].action = Action::Raw;
        b.profiles[0].dpi = 1800;
        b.profiles[0].infrared = true;
        b.profiles[0].samples = 255;
        b.profiles[1].action = Action::Disabled;
        let prefs = p.normalised();
        let saved: Prefs = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(prefs, saved);
        let b = saved.buttons;
        assert_eq!(b.profiles[0].samples, 8);
        assert!(!b.profiles[0].infrared);
        assert_eq!(b.saved["T-MAX"], b.profiles[3]);
        assert_eq!(b.profiles[3].action, Action::Scan);
        assert_eq!(b.profiles[3].film_override(&nv_film::builtin_profiles()).unwrap().1, "kodak-tmax-400");
        assert_eq!(b.profiles[3].film_override(&[]).unwrap().1, "generic-bw-negative");
    }
}
