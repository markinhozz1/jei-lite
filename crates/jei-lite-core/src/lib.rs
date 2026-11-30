//! Regras puras do JEI Lite (Just Enough Items em Rust), sem dependência do jogo.
//!
//! Modela ingredientes, índice invertido de receitas (`R` por saída e `U` por
//! entrada), parser de receitas vanilla JSON, motor de busca multi-token
//! (`@mod`, `#tag`, `-exclusão`) e cálculo de grade/exclusões de UI.

#![forbid(unsafe_code)]

mod ingredient;
mod layout;
mod recipe;
mod search;

pub use ingredient::{Ingredient, ResourceLocation};
pub use layout::{GuiExclusionArea, ItemGridOverlayLayout, Rect};
pub use recipe::{Recipe, RecipeCategory, RecipeRegistry, RecipeSlot, SlotRole};
pub use search::{SearchEngine, SearchToken};
