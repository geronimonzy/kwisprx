//! The models this app offers: `catalog.json`, pinned by revision and SHA-256. The live
//! GigaAM-v4 is made by `scripts/export-gigaam.py` and taken out of its zip by byte ranges.

use std::path::Path;

use serde::Deserialize;

/// The live GigaAM-v4. It needs neither a graphics card nor the engine, so it is also what
/// is left when the engine fails.
pub const GIGAAM: &str = "gigaam-v4";
/// The model of the second pass: GigaAM-v4 without streaming.
pub const REFINER: &str = "gigaam-v4-e2e-rnnt";
/// Tells who speaks in a file; a helper, not a model to dictate with.
pub const DIARIZER: &str = "nemotron-3-diarization";
/// The voice prints by which known people are told; an ONNX file, loaded by the app itself.
pub const VOICES: &str = "redimnet2-b3";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// ONNX files run by the app itself.
    Gigaam,
    /// One GGUF file run by `kwisprx-engine`.
    Gguf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Main,
    More,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// File name once installed.
    pub name: String,
    /// Size once installed.
    pub size: u64,
    pub sha256: String,
    /// Where the zip entry's local header starts, for a part taken out of an archive.
    #[serde(default)]
    pub offset: Option<u64>,
    /// Bytes to download when they differ from `size`.
    #[serde(default)]
    pub stored: Option<u64>,
    /// The downloaded bytes are a raw deflate stream.
    #[serde(default)]
    pub deflate: bool,
}

impl Part {
    pub fn download_size(&self) -> u64 {
        self.stored.unwrap_or(self.size)
    }
}

/// A text for the settings: the same in both languages, or one for each.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(untagged)]
pub enum Text {
    #[default]
    None,
    Same(String),
    Both {
        en: String,
        ru: String,
    },
}

impl Text {
    pub fn get(&self) -> &str {
        match self {
            Self::None => "",
            Self::Same(text) => text,
            Self::Both { en, ru } => crate::lang::tr(en, ru),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// A stable name, such as `gigaam-v4`.
    pub id: String,
    pub name: Text,
    pub group: Group,
    pub live: bool,
    pub kind: Kind,
    pub description: Text,
    /// The languages in words.
    pub languages: Text,
    /// Their codes; none if the model knows nearly all of them.
    pub speaks: Vec<String>,
    #[serde(default)]
    pub memory_mib: u32,
    /// The repository commit the file is taken from; the tests compare it.
    #[serde(default)]
    #[allow(dead_code)]
    pub revision: String,
    /// Tried in this order.
    pub urls: Vec<String>,
    pub parts: Vec<Part>,
}

impl Model {
    pub fn download_size(&self) -> u64 {
        self.parts.iter().map(Part::download_size).sum()
    }

    /// Whether it recognizes the language chosen in the settings.
    pub fn knows(&self, language: &str) -> bool {
        knows(&self.speaks, language)
    }
}

/// Whether a model with this list of languages recognizes `language`.
pub fn knows(speaks: &[String], language: &str) -> bool {
    speaks.is_empty()
        || language == crate::spoken::SEVERAL && speaks.len() > 1
        || speaks.iter().any(|code| code == language)
}

#[derive(Debug, Clone, Deserialize)]
pub struct Catalog {
    pub models: Vec<Model>,
    /// Downloaded like models and never offered for dictation: they recognize no text.
    #[serde(default)]
    pub helpers: Vec<Model>,
}

impl Catalog {
    pub fn parse(text: &str) -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for model in catalog.models.iter().chain(&catalog.helpers) {
            if model.urls.is_empty() || model.parts.is_empty() {
                return Err(format!("{}: nothing to download", model.id));
            }
            for part in &model.parts {
                if Path::new(&part.name).file_name() != Some(part.name.as_ref()) {
                    return Err(format!("{}: bad file name {:?}", model.id, part.name));
                }
                if part.sha256.len() != 64 {
                    return Err(format!("{}: bad checksum", model.id));
                }
            }
        }
        Ok(catalog)
    }

    /// The bundled catalogue; `KWISPRX_CATALOG=file` replaces it, for tests.
    pub fn load() -> Self {
        if let Some(path) = std::env::var_os("KWISPRX_CATALOG") {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| Self::parse(&text))
            {
                Ok(catalog) => return catalog,
                Err(error) => log::error!("{}: {error}", Path::new(&path).display()),
            }
        }
        let mut catalog = Self::bundled();
        if !speech_core::ONNX {
            catalog.models.retain(|model| model.kind != Kind::Gigaam);
            catalog.helpers.retain(|model| model.id != VOICES);
        }
        catalog
    }

    pub fn bundled() -> Self {
        Self::parse(include_str!("../../catalog.json")).expect("the bundled catalogue is valid")
    }

    pub fn get(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    /// The chosen model if it can be used, else the best one that can: for the language first.
    pub fn best(
        &self,
        chosen: &str,
        language: &str,
        usable: impl Fn(&Model) -> bool,
    ) -> Option<&Model> {
        (self.get(chosen).filter(|model| usable(model)))
            .or_else(|| self.speaking(language, &usable))
            .or_else(|| self.models.iter().find(|model| usable(model)))
    }

    /// The best usable model that knows the language.
    pub fn speaking(&self, language: &str, usable: impl Fn(&Model) -> bool) -> Option<&Model> {
        crate::spoken::suggested(language)
            .into_iter()
            .filter_map(|id| self.get(id))
            .chain(&self.models)
            .find(|model| model.knows(language) && usable(model))
    }

    pub fn helper(&self, id: &str) -> Option<&Model> {
        self.helpers.iter().find(|m| m.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The full GigaAM-v4.
    const OWN: &str = "gigaam-v4-e2e-rnnt";

    #[test]
    fn the_diarizer_is_a_pinned_helper_and_not_a_model() {
        let ours = Catalog::bundled();
        assert!(ours.get(DIARIZER).is_none());
        let diarizer = ours.helper(DIARIZER).unwrap();
        assert!(!diarizer.live && diarizer.kind == Kind::Gguf);
        assert!(diarizer.urls.iter().all(|u| u.contains(&diarizer.revision)));
        let [part] = diarizer.parts.as_slice() else {
            panic!("one file")
        };
        assert_eq!(part.size, 108_664_384);
        assert_eq!(part.sha256.len(), 64);
    }

    #[test]
    fn full_gigaam_v4_is_offered_beside_the_live_one() {
        let ours = Catalog::bundled();
        assert_eq!(ours.models[0].id, GIGAAM);
        let full = ours.get(OWN).unwrap();
        assert!(!full.live && full.group == Group::Main);
        assert_ne!(full.name.get(), ours.get(GIGAAM).unwrap().name.get());
        assert_eq!(full.revision, "442d9ac7b0e71f6db48ad8021600a51bf48509c8");
        assert!(full.urls.iter().all(|url| url.contains(&full.revision)));
        let [part] = full.parts.as_slice() else {
            panic!("one file")
        };
        assert_eq!(part.name, "gigaam-v4-e2e-rnnt-Q8_0.gguf");
        assert_eq!(part.size, 255_076_352);
        assert_eq!(
            part.sha256,
            "debd6179b9948beba5c60c0944285e577f732610dd50dee1233884e4b46e3e29"
        );
        assert_eq!(ours.get("gigaam-v3-e2e-ctc").unwrap().group, Group::More);
    }
}
