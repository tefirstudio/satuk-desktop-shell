#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuickToggle {
    pub id: &'static str,
    pub label_key: &'static str,
    pub available: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickSettings {
    pub toggles: Vec<QuickToggle>,
}

impl Default for QuickSettings {
    fn default() -> Self {
        QuickSettings {
            toggles: vec![
                QuickToggle {
                    id: "wifi",
                    label_key: "shell.toggle.wifi",
                    available: true,
                    enabled: false,
                },
                QuickToggle {
                    id: "bluetooth",
                    label_key: "shell.toggle.bluetooth",
                    available: true,
                    enabled: false,
                },
                QuickToggle {
                    id: "airplane",
                    label_key: "shell.toggle.airplane",
                    available: true,
                    enabled: false,
                },
                QuickToggle {
                    id: "nightlight",
                    label_key: "shell.toggle.nightlight",
                    available: true,
                    enabled: false,
                },
            ],
        }
    }
}

impl QuickSettings {
    pub fn toggle(&mut self, id: &str) -> bool {
        match self.toggles.iter_mut().find(|toggle| toggle.id == id) {
            Some(toggle) if toggle.available => {
                toggle.enabled = !toggle.enabled;
                true
            }
            _ => false,
        }
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.toggles
            .iter()
            .find(|toggle| toggle.id == id)
            .map(|toggle| toggle.enabled)
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_toggles_are_data_only() {
        let quick = QuickSettings::default();
        assert_eq!(quick.toggles.len(), 4);
        assert!(
            quick
                .toggles
                .iter()
                .all(|toggle| toggle.available && !toggle.enabled)
        );
    }

    #[test]
    fn toggle_flips_only_known_ids() {
        let mut quick = QuickSettings::default();
        assert!(quick.toggle("wifi"));
        assert!(quick.is_enabled("wifi"));
        assert!(quick.toggle("wifi"));
        assert!(!quick.is_enabled("wifi"));
        assert!(!quick.toggle("unknown"));
    }
}
