//! Registro de receitas com índices invertidos para teclas `R` (receitas) e `U` (usos).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::ingredient::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeCategory {
    CraftingTable,
    Smelting,
    Blasting,
    Smoking,
    Stonecutting,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotRole {
    Input,
    Output,
    Catalyst,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeSlot {
    pub role: SlotRole,
    pub item_id: String,
    pub count: u32,
    pub x: i32,
    pub y: i32,
}

impl RecipeSlot {
    #[must_use]
    pub fn input(item_id: impl Into<String>, count: u32, x: i32, y: i32) -> Self {
        Self {
            role: SlotRole::Input,
            item_id: item_id.into(),
            count,
            x,
            y,
        }
    }

    #[must_use]
    pub fn output(item_id: impl Into<String>, count: u32, x: i32, y: i32) -> Self {
        Self {
            role: SlotRole::Output,
            item_id: item_id.into(),
            count,
            x,
            y,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub id: ResourceLocation,
    pub category: RecipeCategory,
    pub slots: Vec<RecipeSlot>,
}

impl Recipe {
    #[must_use]
    pub fn new(id: ResourceLocation, category: RecipeCategory) -> Self {
        Self {
            id,
            category,
            slots: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_slot(mut self, slot: RecipeSlot) -> Self {
        self.slots.push(slot);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct RecipeRegistry {
    recipes: Vec<Recipe>,
    by_output: BTreeMap<String, Vec<usize>>,
    by_input: BTreeMap<String, Vec<usize>>,
}

impl RecipeRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, recipe: Recipe) {
        let idx = self.recipes.len();
        for slot in &recipe.slots {
            match slot.role {
                SlotRole::Output => {
                    let list = self.by_output.entry(slot.item_id.clone()).or_default();
                    if !list.contains(&idx) {
                        list.push(idx);
                    }
                }
                SlotRole::Input | SlotRole::Catalyst => {
                    let list = self.by_input.entry(slot.item_id.clone()).or_default();
                    if !list.contains(&idx) {
                        list.push(idx);
                    }
                }
            }
        }
        self.recipes.push(recipe);
    }

    /// Tecla `R`: receitas que produzem `item_id`.
    #[must_use]
    pub fn recipes_for_output(&self, item_id: &str) -> Vec<&Recipe> {
        let key = ResourceLocation::parse(item_id).full_id();
        self.by_output
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(|&idx| self.recipes.get(idx))
            .collect()
    }

    /// Tecla `U`: receitas que consomem `item_id`.
    #[must_use]
    pub fn uses_of_input(&self, item_id: &str) -> Vec<&Recipe> {
        let key = ResourceLocation::parse(item_id).full_id();
        self.by_input
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(|&idx| self.recipes.get(idx))
            .collect()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.recipes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.recipes.is_empty()
    }

    #[must_use]
    pub fn indexed_item_ids(&self) -> Vec<String> {
        self.by_output
            .keys()
            .chain(self.by_input.keys())
            .cloned()
            .collect()
    }

    /// Lê uma receita JSON vanilla (`shaped`, `shapeless`, `smelting`, etc.) e registra.
    pub fn load_vanilla_json(&mut self, id: &str, json_text: &str) -> Result<(), serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(json_text)?;
        let rtype = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let category = if rtype.contains("smelting") {
            RecipeCategory::Smelting
        } else if rtype.contains("blasting") {
            RecipeCategory::Blasting
        } else if rtype.contains("smoking") {
            RecipeCategory::Smoking
        } else if rtype.contains("stonecutting") {
            RecipeCategory::Stonecutting
        } else if rtype.contains("crafting") {
            RecipeCategory::CraftingTable
        } else {
            RecipeCategory::Custom
        };

        let mut recipe = Recipe::new(ResourceLocation::parse(id), category);
        if let Some(result_id) = value
            .get("result")
            .and_then(|r| r.get("id").or_else(|| r.get("item")))
            .and_then(|v| v.as_str())
        {
            let count = value
                .get("result")
                .and_then(|r| r.get("count"))
                .and_then(|v| v.as_u64())
                .unwrap_or(1) as u32;
            recipe = recipe.with_slot(RecipeSlot::output(result_id, count, 120, 35));
        }

        if let Some(ingredients) = value.get("ingredients").and_then(|v| v.as_array()) {
            for (i, ing) in ingredients.iter().enumerate() {
                if let Some(item_id) = extract_ingredient_id(ing) {
                    let col = (i % 3) as i32;
                    let row = (i / 3) as i32;
                    recipe = recipe.with_slot(RecipeSlot::input(item_id, 1, col, row));
                }
            }
        } else if let Some(ing) = value.get("ingredient") {
            if let Some(item_id) = extract_ingredient_id(ing) {
                recipe = recipe.with_slot(RecipeSlot::input(item_id, 1, 1, 1));
            }
        } else if let Some(key_map) = value.get("key").and_then(|v| v.as_object()) {
            if let Some(pattern) = value.get("pattern").and_then(|v| v.as_array()) {
                for (row, line_val) in pattern.iter().enumerate().take(3) {
                    let Some(line) = line_val.as_str() else {
                        continue;
                    };
                    for (col, ch) in line.chars().enumerate().take(3) {
                        if ch == ' ' {
                            continue;
                        }
                        let mut key_buf = [0u8; 4];
                        let key_str = ch.encode_utf8(&mut key_buf);
                        if let Some(ing) = key_map.get(key_str) {
                            if let Some(item_id) = extract_ingredient_id(ing) {
                                recipe = recipe.with_slot(RecipeSlot::input(
                                    item_id,
                                    1,
                                    col as i32,
                                    row as i32,
                                ));
                            }
                        }
                    }
                }
            } else {
                for (i, (_, ing)) in key_map.iter().enumerate() {
                    if let Some(item_id) = extract_ingredient_id(ing) {
                        let col = (i % 3) as i32;
                        let row = (i / 3) as i32;
                        recipe = recipe.with_slot(RecipeSlot::input(item_id, 1, col, row));
                    }
                }
            }
        }

        self.register(recipe);
        Ok(())
    }
}

fn extract_ingredient_id(val: &serde_json::Value) -> Option<&str> {
    if let Some(s) = val.as_str() {
        return Some(s);
    }
    if let Some(arr) = val.as_array() {
        return arr.first().and_then(extract_ingredient_id);
    }
    val.get("item")
        .or_else(|| val.get("tag"))
        .and_then(|v| v.as_str())
}
