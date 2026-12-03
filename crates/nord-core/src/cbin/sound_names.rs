//! Sound file names as Nord ships them: `<name> <size> <version>`, e.g.
//! `EP1 Deep Timbre Lrg 6.1`, `Royal Grand 3D XL5.3`, `Wurlitzer 1  6.3` (no size, two spaces),
//! `Bassoon Mellotron_M400 4.1` (samples carry no size).
//!
//! A program stores only the name hash of the sound it was made with, so a library holding the
//! same piano in another size or version does not match it exactly. Nord Sound Manager maps
//! "missing Piano files ... to pianos with the same name, regardless of version or size"
//! (nordkeyboards.com Nord Sound Manager page, checked 2026-12-03). This module does the same
//! offline: from each file name it spells the names the same sound could have had in other sizes
//! and versions; `SoundFolder` hashes them to find the closest file for a program's hash.

/// Piano sizes of the Nord Piano Library, smallest first.
/// EMPIRICAL: the size words in the stems of 63 `.npno` files of the Nord Piano Library
/// (Sml, Med, Lrg, XL); confirm against the library list if a new word appears.
pub const SIZES: [&str; 4] = ["Sml", "Med", "Lrg", "XL"];

/// Versions tried, `major.minor`.
/// ASSUMED: library versions stay within `1.0..=7.20` (seen: pianos 5.2..6.3, samples
/// 3.0..4.12); widen when a newer library format appears.
pub const MAJORS: std::ops::RangeInclusive<u32> = 1..=7;
/// Minor versions tried (see [`MAJORS`]).
pub const MINORS: std::ops::RangeInclusive<u32> = 0..=20;

/// A parsed sound name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundName {
    /// The name without size and version, trailing spaces removed (`EP1 Deep Timbre`).
    pub prefix: String,
    /// Size word, if any (`Lrg`).
    pub size: Option<&'static str>,
    /// `(major, minor)`, if the name ends in a version.
    pub version: Option<(u32, u32)>,
}

impl SoundName {
    /// Splits `stem` into prefix, size and version. A name without a trailing version is all
    /// prefix (it has no variants).
    pub fn parse(stem: &str) -> Self {
        let trimmed = stem.trim_end();
        let (head, last) = match trimmed.rfind(' ') {
            Some(i) => (&trimmed[..i], &trimmed[i + 1..]),
            None => ("", trimmed),
        };
        // Glued size + version (`XL5.3`).
        let (glued, ver_text) = match SIZES.iter().find(|s| last.starts_with(**s)) {
            Some(s) if parse_version(&last[s.len()..]).is_some() => (Some(*s), &last[s.len()..]),
            _ => (None, last),
        };
        let Some(version) = parse_version(ver_text) else {
            return Self {
                prefix: trimmed.to_string(),
                size: None,
                version: None,
            };
        };
        if glued.is_some() {
            return Self {
                prefix: head.trim_end().to_string(),
                size: glued,
                version: Some(version),
            };
        }
        let head = head.trim_end();
        let (prefix, size) = match head.rfind(' ') {
            Some(i) => match SIZES.iter().find(|s| **s == &head[i + 1..]) {
                Some(s) => (&head[..i], Some(*s)),
                None => (head, None),
            },
            None => match SIZES.iter().find(|s| **s == head) {
                Some(s) => ("", Some(*s)),
                None => (head, None),
            },
        };
        Self {
            prefix: prefix.trim_end().to_string(),
            size,
            version: Some(version),
        }
    }

    /// Every spelling of this sound in another size or version: `prefix size version`,
    /// `prefix sizeversion`, and without a size `prefix  version` / `prefix version`.
    /// `with_sizes` is false for samples (they have no size). Empty when the name has no version.
    /// Each comes with the size it names (`None` for the size-less spellings).
    pub fn variants(&self, with_sizes: bool) -> Vec<(String, Option<&'static str>)> {
        if self.version.is_none() || self.prefix.is_empty() {
            return Vec::new();
        }
        let p = &self.prefix;
        let mut out = Vec::new();
        for major in MAJORS {
            for minor in MINORS {
                let v = format!("{major}.{minor}");
                out.push((format!("{p}  {v}"), None));
                out.push((format!("{p} {v}"), None));
                if with_sizes {
                    for s in SIZES {
                        out.push((format!("{p} {s} {v}"), Some(s)));
                        out.push((format!("{p} {s}{v}"), Some(s)));
                    }
                }
            }
        }
        out
    }

    /// Position of the size in [`SIZES`] (`None` without a size).
    pub fn size_rank(&self) -> Option<usize> {
        self.size.and_then(|s| SIZES.iter().position(|x| *x == s))
    }
}

fn parse_version(t: &str) -> Option<(u32, u32)> {
    let (a, b) = t.split_once('.')?;
    if a.is_empty()
        || b.is_empty()
        || !a.bytes().all(|c| c.is_ascii_digit())
        || !b.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((a.parse().ok()?, b.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(stem: &str) -> (String, Option<&'static str>, Option<(u32, u32)>) {
        let n = SoundName::parse(stem);
        (n.prefix, n.size, n.version)
    }

    #[test]
    fn the_names_of_the_nord_libraries_split_into_prefix_size_and_version() {
        assert_eq!(
            p("EP1 Deep Timbre Lrg 6.1"),
            ("EP1 Deep Timbre".into(), Some("Lrg"), Some((6, 1)))
        );
        assert_eq!(
            p("EP5 BrightTines XL 6.1"),
            ("EP5 BrightTines".into(), Some("XL"), Some((6, 1)))
        );
        assert_eq!(
            p("Royal Grand 3D XL5.3"),
            ("Royal Grand 3D".into(), Some("XL"), Some((5, 3)))
        );
        assert_eq!(
            p("Wurlitzer 1  6.3"),
            ("Wurlitzer 1".into(), None, Some((6, 3)))
        );
        assert_eq!(
            p("Silver EP  Sml 5.2"),
            ("Silver EP".into(), Some("Sml"), Some((5, 2)))
        );
        assert_eq!(
            p("EPiano 1    Mk I Low Deep  5.3"),
            ("EPiano 1    Mk I Low Deep".into(), None, Some((5, 3)))
        );
        assert_eq!(
            p("Bassoon Mellotron_M400 4.12"),
            ("Bassoon Mellotron_M400".into(), None, Some((4, 12)))
        );
        assert_eq!(p("Grand Lady"), ("Grand Lady".into(), None, None));
        assert_eq!(p("Pad 4.x"), ("Pad 4.x".into(), None, None));
        assert_eq!(
            SoundName::parse("EP1 Deep Timbre Lrg 6.1").size_rank(),
            Some(2)
        );
    }

    #[test]
    fn variants_spell_the_same_sound_in_other_sizes_and_versions() {
        let v = SoundName::parse("EP1 Deep Timbre Lrg 6.1").variants(true);
        for want in [
            "EP1 Deep Timbre Lrg 6.0",
            "EP1 Deep Timbre XL 6.1",
            "EP1 Deep Timbre Sml 5.3",
            "EP1 Deep Timbre XL5.3",
            "EP1 Deep Timbre  6.1",
        ] {
            assert!(v.iter().any(|(x, _)| x == want), "{want}");
        }
        let s = SoundName::parse("Bassoon Mellotron_M400 4.1").variants(false);
        assert!(s.iter().any(|(x, _)| x == "Bassoon Mellotron_M400 4.2"));
        assert!(
            s.iter().all(|(x, sz)| sz.is_none() && !x.contains("Lrg")),
            "samples have no size"
        );
        assert!(v.contains(&("EP1 Deep Timbre XL 6.0".to_string(), Some("XL"))));
        assert!(SoundName::parse("Grand Lady").variants(true).is_empty());
    }
}
