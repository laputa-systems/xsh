const X86_64: &[&str] = &["aes", "pclmulqdq", "bmi1", "bmi2", "adx", "popcnt", "avx", "avx2"];
const AARCH64: &[&str] = &["neon", "aes", "pmull", "sha2"];

/// The features Graviola needs and this processor lacks, separated by commas.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissingFeatures(pub String);

impl std::fmt::Display for MissingFeatures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Graviola requires missing CPU features: {}", self.0)
    }
}

impl std::error::Error for MissingFeatures {}

pub fn missing(required: &[&'static str], has: impl Fn(&str) -> bool) -> Option<String> {
    let absent: Vec<_> = required.iter().copied().filter(|feature| !has(feature)).collect();
    (!absent.is_empty()).then(|| absent.join(", "))
}

pub fn require() -> Result<(), MissingFeatures> {
    let required = if cfg!(target_arch = "x86_64") { X86_64 } else if cfg!(target_arch = "aarch64") { AARCH64 } else {
        return Err(MissingFeatures("a supported processor architecture".into()));
    };
    missing(required, detected).map_or(Ok(()), |features| Err(MissingFeatures(features)))
}

#[cfg(target_arch = "x86_64")]
fn detected(feature: &str) -> bool {
    match feature {
        "aes" => std::arch::is_x86_feature_detected!("aes"),
        "pclmulqdq" => std::arch::is_x86_feature_detected!("pclmulqdq"),
        "bmi1" => std::arch::is_x86_feature_detected!("bmi1"),
        "bmi2" => std::arch::is_x86_feature_detected!("bmi2"),
        "adx" => std::arch::is_x86_feature_detected!("adx"),
        "popcnt" => std::arch::is_x86_feature_detected!("popcnt"),
        "avx" => std::arch::is_x86_feature_detected!("avx"),
        "avx2" => std::arch::is_x86_feature_detected!("avx2"),
        _ => false,
    }
}

#[cfg(target_arch = "aarch64")]
fn detected(feature: &str) -> bool {
    match feature {
        "neon" => std::arch::is_aarch64_feature_detected!("neon"),
        "aes" => std::arch::is_aarch64_feature_detected!("aes"),
        "pmull" => std::arch::is_aarch64_feature_detected!("pmull"),
        "sha2" => std::arch::is_aarch64_feature_detected!("sha2"),
        _ => false,
    }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
fn detected(_: &str) -> bool { false }

#[cfg(test)]
mod tests {
    use super::{AARCH64, X86_64, missing};

    #[test]
    fn reports_every_missing_feature() {
        assert_eq!(missing(X86_64, |_| true), None);
        assert_eq!(missing(X86_64, |_| false), Some(X86_64.join(", ")));
        assert_eq!(missing(X86_64, |feature| feature != "bmi2" && feature != "avx").as_deref(), Some("bmi2, avx"));
        assert_eq!(missing(&[], |_| false), None);
    }

    #[test]
    fn lists_match_vendored_ssh_gate() {
        let source = include_str!("../../oxish-client/src/cpu.rs");
        for (arch, expected) in [("x86_64", X86_64), ("aarch64", AARCH64)] {
            let section = source.split(&format!("#[cfg(target_arch = \"{arch}\")]\nconst REQUIRED:")).nth(1).unwrap();
            let list = section.split_once("= &[").unwrap().1.split_once("];").unwrap().0;
            let parsed: Vec<_> = list.split(',').map(|feature| feature.trim().trim_matches('"')).filter(|feature| !feature.is_empty()).collect();
            assert_eq!(parsed, expected);
        }
    }
}
