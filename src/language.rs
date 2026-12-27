use crate::scan::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    English,
    German,
}

impl Language {
    pub fn from_code(code: Option<&str>) -> Self {
        match code {
            Some("de") => Self::German,
            _ => Self::English,
        }
    }

    pub fn code(self) -> &'static str {
        self.t("en", "de")
    }

    pub fn t(self, en: &'static str, de: &'static str) -> &'static str {
        match self {
            Self::English => en,
            Self::German => de,
        }
    }

    pub fn category(self, kind: Kind) -> &'static str {
        match kind {
            Kind::Node => "node_modules",
            Kind::Rust => "Rust target",
            Kind::Python => "Python venv",
            Kind::Build => self.t("Build artifacts", "Build-Artefakte"),
            Kind::Package => self.t("Package caches", "Paket-Caches"),
        }
    }

    pub fn size(self, n: u64) -> String {
        let mut value = n as f64;
        let mut unit = "B";
        for next in ["KB", "MB", "GB", "TB", "PB"] {
            if value < 1000. {
                break;
            }
            value /= 1000.;
            unit = next;
        }
        let digits = usize::from(unit != "B" && value < 100. && value.fract() >= 0.05);
        format!("{value:.digits$} {unit}").replace('.', self.t(".", ","))
    }

    pub fn age(self, days: u64) -> String {
        match days {
            0 => self.t("Today", "Heute").into(),
            1 => self.t("Yesterday", "Gestern").into(),
            n if self == Self::German => format!("Vor {n} Tagen"),
            n => format!("{n} days ago"),
        }
    }

    pub fn age_label(self, n: u64) -> String {
        if n == 0 {
            self.t("Any age", "Jedes Alter").into()
        } else if self == Self::German {
            format!("Ab {n} Tagen")
        } else {
            format!("{n}+ days")
        }
    }

    pub fn tmp_hint(self, tmpfs: bool) -> &'static str {
        if tmpfs {
            self.t(
                "Files in /tmp on tmpfs are cleared on reboot.",
                "Dateien in /tmp auf tmpfs verschwinden beim Neustart.",
            )
        } else {
            self.t(
                "Files in /tmp may be cleared on reboot, depending on system settings.",
                "Je nach Systemeinstellung wird /tmp beim Neustart geleert.",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn english_by_default_and_german_by_choice() {
        let en = Language::from_code(None);
        assert_eq!(en, Language::English);
        assert_eq!(en.size(1_500_000), "1.5 MB");
        let de = Language::from_code(Some("de"));
        assert_eq!(de.age(76), "Vor 76 Tagen");
        assert_eq!(de.size(1_500_000), "1,5 MB");
        assert_eq!(de.code(), "de");
        assert_eq!(Language::from_code(Some("xx")), en);
    }
}
