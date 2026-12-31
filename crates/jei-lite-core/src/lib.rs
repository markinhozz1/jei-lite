//! Regras puras do JEI Lite (Just Enough Items em Rust), sem dependência do jogo.
//!
//! Modela ingredientes, índice invertido de receitas (`R` por saída e `U` por
//! entrada), parser de receitas vanilla/mods JSON, motor de busca multi-token
//! (`@mod`, `#tag`, `$tooltip`, `&id`, `%tab`, `-exclusão`, `|` OR, `"aspas"`),
//! histórico de busca, configurações/favoritos e cálculo de grade/exclusões de UI.

#![forbid(unsafe_code)]

mod config;
mod ingredient;
mod layout;
mod recipe;
mod search;

pub use config::{JeiConfig, SortMode};
pub use ingredient::{mod_search_aliases, pretty_mod_name, Ingredient, ResourceLocation};
pub use layout::{GuiExclusionArea, ItemGridOverlayLayout, Rect};
pub use recipe::{Recipe, RecipeCategory, RecipeRegistry, RecipeSlot, SlotRole};
pub use search::{SearchEngine, SearchHistory, SearchToken};
