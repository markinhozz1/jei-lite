//! Identificadores, ingredientes e metadados de mods indexáveis no JEI Lite.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResourceLocation {
    pub namespace: String,
    pub path: String,
}

impl ResourceLocation {
    #[must_use]
    pub fn new(namespace: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            path: path.into(),
        }
    }

    #[must_use]
    pub fn parse(id: &str) -> Self {
        let trimmed = id.trim();
        if let Some((ns, path)) = trimmed.split_once(':') {
            Self::new(ns, path)
        } else {
            Self::new("minecraft", trimmed)
        }
    }

    #[must_use]
    pub fn full_id(&self) -> String {
        format!("{}:{}", self.namespace, self.path)
    }
}

impl fmt::Display for ResourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

/// Nome amigável para exibição no tooltip e na busca `@mod`.
#[must_use]
pub fn pretty_mod_name(namespace: &str) -> String {
    match namespace {
        "minecraft" => "Minecraft".to_string(),
        "ae2" => "Applied Energistics 2".to_string(),
        "extendedae" => "ExtendedAE".to_string(),
        "voidworks" => "Voidworks (EnderIO)".to_string(),
        "farmersdelight" => "Farmer's Delight".to_string(),
        "essence_crops" => "Essence Crops (Mystical)".to_string(),
        "apiaryworks" => "Apiaryworks (Productive Bees)".to_string(),
        "agritechtwo" => "Agritech Two".to_string(),
        "cobblemon" => "Cobblemon".to_string(),
        "sophisticatedbackpacks" => "Sophisticated Backpacks".to_string(),
        "sophisticatedstorage" => "Sophisticated Storage".to_string(),
        "conduitx" => "ConduitX (Pipez)".to_string(),
        "apotheosis" => "Apotheosis".to_string(),
        "aldeoes_lite" => "Aldeões Lite".to_string(),
        "backpacks_lite" => "Backpacks Lite".to_string(),
        "easy_villagers" => "Easy Villagers".to_string(),
        "runestones" => "Runestones".to_string(),
        "explorers_compass" => "Explorer's Compass".to_string(),
        "natures_compass" => "Nature's Compass".to_string(),
        "horizon_atlas" => "Horizon Atlas".to_string(),
        "sightline" => "Sightline".to_string(),
        "veinbreaker" => "Veinbreaker".to_string(),
        "create" | "create_lite" => "Create".to_string(),
        "jei_lite" => "JEI Lite".to_string(),
        other => other
            .split(['_', '-'])
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut chars = w.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Aliases extras de busca para mods rebrandeados no ecossistema Horizon.
#[must_use]
pub fn mod_search_aliases(namespace: &str) -> &'static [&'static str] {
    match namespace {
        "voidworks" => &["enderio", "ender"],
        "essence_crops" => &["mystical", "mysticalagriculture", "ma"],
        "apiaryworks" => &["productivebees", "bees"],
        "conduitx" => &["pipez", "pipes"],
        "ae2" => &["applied", "appliedenergistics"],
        "sophisticatedbackpacks" => &["sbp", "backpack"],
        "sophisticatedstorage" => &["ss", "storage"],
        "farmersdelight" => &["fd", "farmers"],
        "horizon_atlas" => &["journeymap", "map", "atlas"],
        "sightline" => &["jade", "waila", "hwyla"],
        _ => &[],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: ResourceLocation,
    pub display_name: String,
    pub mod_name: String,
    pub tags: Vec<String>,
    pub tooltips: Vec<String>,
    pub creative_tabs: Vec<String>,
}

impl Ingredient {
    #[must_use]
    pub fn new(id: ResourceLocation, display_name: impl Into<String>) -> Self {
        let mod_name = pretty_mod_name(&id.namespace);
        Self {
            id,
            display_name: display_name.into(),
            mod_name,
            tags: Vec::new(),
            tooltips: Vec::new(),
            creative_tabs: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_mod_name(mut self, mod_name: impl Into<String>) -> Self {
        self.mod_name = mod_name.into();
        self
    }

    #[must_use]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    #[must_use]
    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tooltips.push(tip.into());
        self
    }

    #[must_use]
    pub fn with_creative_tab(mut self, tab: impl Into<String>) -> Self {
        self.creative_tabs.push(tab.into());
        self
    }
}
