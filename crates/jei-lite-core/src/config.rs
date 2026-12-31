//! Configurações, favoritos (bookmarks), itens ocultos e modo de ordenação do JEI Lite.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    #[default]
    Creative,
    Name,
    ModId,
}

impl SortMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Creative => "Criativo",
            Self::Name => "Nome (A-Z)",
            Self::ModId => "Mod ID",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Creative => Self::Name,
            Self::Name => Self::ModId,
            Self::ModId => Self::Creative,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JeiConfig {
    pub overlay_enabled: bool,
    pub show_bookmarks: bool,
    pub cheat_mode: bool,
    pub edit_mode: bool,
    pub show_mod_name: bool,
    pub show_item_id: bool,
    pub sort_mode: SortMode,
    pub bookmarks: Vec<String>,
    pub hidden_items: BTreeSet<String>,
}

impl Default for JeiConfig {
    fn default() -> Self {
        Self {
            overlay_enabled: true,
            show_bookmarks: true,
            cheat_mode: false,
            edit_mode: false,
            show_mod_name: true,
            show_item_id: true,
            sort_mode: SortMode::Creative,
            bookmarks: Vec::new(),
            hidden_items: BTreeSet::new(),
        }
    }
}

impl JeiConfig {
    /// Alterna um item nos favoritos. Retorna `true` se foi adicionado.
    pub fn toggle_bookmark(&mut self, item_id: &str) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|id| id == item_id) {
            self.bookmarks.remove(pos);
            false
        } else {
            self.bookmarks.push(item_id.to_string());
            true
        }
    }

    #[must_use]
    pub fn is_bookmarked(&self, item_id: &str) -> bool {
        self.bookmarks.iter().any(|id| id == item_id)
    }

    /// Alterna se um item está oculto. Retorna `true` se ficou oculto.
    pub fn toggle_hidden(&mut self, item_id: &str) -> bool {
        if self.hidden_items.contains(item_id) {
            self.hidden_items.remove(item_id);
            false
        } else {
            self.hidden_items.insert(item_id.to_string());
            true
        }
    }

    pub fn restore_hidden(&mut self) -> usize {
        let count = self.hidden_items.len();
        self.hidden_items.clear();
        count
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}
