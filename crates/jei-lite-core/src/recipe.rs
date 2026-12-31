//! Registro de receitas com índices invertidos para teclas `R` (receitas) e `U` (usos),
//! metadados (tempo de cozimento, XP, chance, durabilidade) e suporte a receitas de mods.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::ingredient::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeCategory {
    CraftingTable,
    Smelting,
    Blasting,
    Smoking,
    CampfireCooking,
    Stonecutting,
    Smithing,
    Brewing,
    Fuel,
    Composting,
    ModMachine,
    Custom,
}

impl RecipeCategory {
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::CraftingTable => "Craft",
            Self::Smelting => "Forno",
            Self::Blasting => "Alto",
            Self::Smoking => "Fumo",
            Self::CampfireCooking => "Fogueira",
            Self::Stonecutting => "Corte",
            Self::Smithing => "Ferraria",
            Self::Brewing => "Poção",
            Self::Fuel => "Combust.",
            Self::Composting => "Compost.",
            Self::ModMachine => "Máquina",
            Self::Custom => "Extra",
        }
    }

    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::CraftingTable => "Bancada",
            Self::Smelting => "Fornalha",
            Self::Blasting => "Alto-Forno",
            Self::Smoking => "Defumador",
            Self::CampfireCooking => "Fogueira",
            Self::Stonecutting => "Cortador de Pedra",
            Self::Smithing => "Ferraria",
            Self::Brewing => "Suporte de Poções",
            Self::Fuel => "Combustível",
            Self::Composting => "Composteira",
            Self::ModMachine => "Máquina de Mod",
            Self::Custom => "Customizada",
        }
    }

    #[must_use]
    pub const fn is_furnace_like(self) -> bool {
        matches!(
            self,
            Self::Smelting | Self::Blasting | Self::Smoking | Self::CampfireCooking
        )
    }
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
    pub alternatives: Vec<String>,
    pub count: u32,
    pub x: i32,
    pub y: i32,
}

impl RecipeSlot {
    #[must_use]
    pub fn input(item_id: impl Into<String>, count: u32, x: i32, y: i32) -> Self {
        let id = item_id.into();
        Self {
            role: SlotRole::Input,
            alternatives: vec![id.clone()],
            item_id: id,
            count,
            x,
            y,
        }
    }

    #[must_use]
    pub fn input_multi(alternatives: Vec<String>, count: u32, x: i32, y: i32) -> Self {
        let primary = alternatives.first().cloned().unwrap_or_default();
        Self {
            role: SlotRole::Input,
            item_id: primary,
            alternatives,
            count,
            x,
            y,
        }
    }

    #[must_use]
    pub fn catalyst(item_id: impl Into<String>, count: u32, x: i32, y: i32) -> Self {
        let id = item_id.into();
        Self {
            role: SlotRole::Catalyst,
            alternatives: vec![id.clone()],
            item_id: id,
            count,
            x,
            y,
        }
    }

    #[must_use]
    pub fn output(item_id: impl Into<String>, count: u32, x: i32, y: i32) -> Self {
        let id = item_id.into();
        Self {
            role: SlotRole::Output,
            alternatives: vec![id.clone()],
            item_id: id,
            count,
            x,
            y,
        }
    }

    #[must_use]
    pub fn with_alternatives(mut self, alts: Vec<String>) -> Self {
        if !alts.is_empty() {
            self.item_id = alts[0].clone();
            self.alternatives = alts;
        }
        self
    }

    /// Seleciona o item ativo com base no tick (rotação estilo JEI).
    #[must_use]
    pub fn active_item(&self, cycle_index: usize) -> &str {
        if self.alternatives.is_empty() {
            return &self.item_id;
        }
        &self.alternatives[cycle_index % self.alternatives.len()]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub id: ResourceLocation,
    pub category: RecipeCategory,
    pub type_id: String,
    pub slots: Vec<RecipeSlot>,
    pub cooking_time: Option<u32>,
    pub experience: Option<f32>,
    pub chance: Option<f32>,
    pub durability_cost: Option<u32>,
    pub note: Option<String>,
}

impl Recipe {
    #[must_use]
    pub fn new(id: ResourceLocation, category: RecipeCategory) -> Self {
        Self {
            id,
            category,
            type_id: String::new(),
            slots: Vec::new(),
            cooking_time: None,
            experience: None,
            chance: None,
            durability_cost: None,
            note: None,
        }
    }

    #[must_use]
    pub fn with_type_id(mut self, type_id: impl Into<String>) -> Self {
        self.type_id = type_id.into();
        self
    }

    #[must_use]
    pub fn with_slot(mut self, slot: RecipeSlot) -> Self {
        self.slots.push(slot);
        self
    }

    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct RecipeRegistry {
    recipes: Vec<Recipe>,
    by_output: BTreeMap<String, Vec<usize>>,
    by_input: BTreeMap<String, Vec<usize>>,
    by_mod: BTreeMap<String, usize>,
}

impl RecipeRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, recipe: Recipe) {
        let idx = self.recipes.len();
        *self.by_mod.entry(recipe.id.namespace.clone()).or_insert(0) += 1;

        for slot in &recipe.slots {
            let ids = if slot.alternatives.is_empty() {
                std::slice::from_ref(&slot.item_id)
            } else {
                slot.alternatives.as_slice()
            };
            for raw_id in ids {
                let normalized = normalize_slot_key(raw_id);
                if normalized.is_empty() {
                    continue;
                }
                match slot.role {
                    SlotRole::Output => {
                        let list = self.by_output.entry(normalized).or_default();
                        if !list.contains(&idx) {
                            list.push(idx);
                        }
                    }
                    SlotRole::Input | SlotRole::Catalyst => {
                        let list = self.by_input.entry(normalized).or_default();
                        if !list.contains(&idx) {
                            list.push(idx);
                        }
                    }
                }
            }
        }
        self.recipes.push(recipe);
    }

    /// Registra um combustível de fornalha (`U` mostra a aba Combustível).
    pub fn register_fuel(&mut self, item_id: &str, burn_ticks: i32) {
        if burn_ticks <= 0 {
            return;
        }
        let loc = ResourceLocation::parse(item_id);
        let recipe = Recipe::new(
            ResourceLocation::new("jei_lite", format!("fuel/{}/{}", loc.namespace, loc.path)),
            RecipeCategory::Fuel,
        )
        .with_type_id("jei_lite:fuel")
        .with_slot(RecipeSlot::input(loc.full_id(), 1, 0, 1))
        .with_note(format!(
            "{} ticks ({:.1} itens)",
            burn_ticks,
            burn_ticks as f32 / 200.0
        ));
        let mut r = recipe;
        r.cooking_time = Some(burn_ticks as u32);
        self.register(r);
    }

    /// Registra um item compostável (`U` mostra a aba Composteira).
    pub fn register_compost(&mut self, item_id: &str, chance: f32) {
        if chance <= 0.0 {
            return;
        }
        let loc = ResourceLocation::parse(item_id);
        let mut recipe = Recipe::new(
            ResourceLocation::new(
                "jei_lite",
                format!("compost/{}/{}", loc.namespace, loc.path),
            ),
            RecipeCategory::Composting,
        )
        .with_type_id("jei_lite:composting")
        .with_slot(RecipeSlot::input(loc.full_id(), 1, 0, 1))
        .with_slot(RecipeSlot::output("minecraft:bone_meal", 1, 2, 1))
        .with_note(format!("{:.0}% chance", chance * 100.0));
        recipe.chance = Some(chance);
        self.register(recipe);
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

    /// Tecla `U`: receitas que consomem `item_id` (inclui tags passadas como `#...` se indexadas).
    #[must_use]
    pub fn uses_of_input(&self, item_id: &str) -> Vec<&Recipe> {
        let key = normalize_slot_key(item_id);
        self.by_input
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(|&idx| self.recipes.get(idx))
            .collect()
    }

    /// Todos os usos combinando o ID exato do item e todas as tags que ele possui.
    #[must_use]
    pub fn uses_of_input_with_tags(&self, item_id: &str, tags: &[String]) -> Vec<&Recipe> {
        let mut seen = Vec::new();
        let mut out = Vec::new();
        for key in std::iter::once(normalize_slot_key(item_id))
            .chain(tags.iter().map(|t| format!("#{}", t.trim_start_matches('#'))))
        {
            if let Some(indices) = self.by_input.get(&key) {
                for &idx in indices {
                    if !seen.contains(&idx) {
                        seen.push(idx);
                        if let Some(r) = self.recipes.get(idx) {
                            out.push(r);
                        }
                    }
                }
            }
        }
        out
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
    pub fn counts_by_mod(&self) -> &BTreeMap<String, usize> {
        &self.by_mod
    }

    #[must_use]
    pub fn indexed_item_ids(&self) -> Vec<String> {
        self.by_output
            .keys()
            .chain(self.by_input.keys())
            .filter(|k| !k.starts_with('#'))
            .cloned()
            .collect()
    }

    /// Lê uma receita JSON vanilla ou de mod (`shaped`, `shapeless`, `transmute`, `dye`,
    /// `smelting`, `blasting`, `smoking`, `campfire_cooking`, `stonecutting`, `smithing_*`,
    /// `agritechtwo:durability_shapeless`, ou máquinas customizadas genéricas).
    pub fn load_vanilla_json(&mut self, id: &str, json_text: &str) -> Result<(), serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(json_text)?;
        let rtype = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let category = classify_recipe_type(rtype);

        let mut recipe = Recipe::new(ResourceLocation::parse(id), category).with_type_id(rtype);

        // Metadados de fornalha / fogueira
        if let Some(ct) = value.get("cookingtime").and_then(|v| v.as_u64()) {
            recipe.cooking_time = Some(ct as u32);
        }
        if let Some(xp) = value.get("experience").and_then(|v| v.as_f64()) {
            recipe.experience = Some(xp as f32);
        }

        // Saídas: `result`, `output`, `results`, `outputs`
        append_outputs(&mut recipe, &value);

        // Crafting transmute (sophisticatedbackpacks, etc.)
        if rtype.ends_with("crafting_transmute") {
            if let Some(alts) = value.get("input").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, 0, 1));
                }
            }
            if let Some(alts) = value.get("material").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, 1, 1));
                }
            }
            recipe.note = Some("Transmuta preservando dados".to_string());
        } else if rtype.ends_with("crafting_dye") {
            if let Some(alts) = value.get("item").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, 0, 1));
                }
            }
            if let Some(alts) = value.get("dye").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, 1, 1));
                }
            }
            recipe.note = Some("Tingimento".to_string());
        } else if category == RecipeCategory::Smithing {
            if let Some(alts) = value.get("template").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::catalyst(alts[0].clone(), 1, 0, 1).with_alternatives(alts));
                }
            }
            if let Some(alts) = value.get("base").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, 1, 1));
                }
            }
            if let Some(alts) = value.get("addition").map(extract_ingredient_ids) {
                if !alts.is_empty() {
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, 2, 1));
                }
            }
        } else if let Some(ingredients) = value
            .get("ingredients")
            .or_else(|| value.get("inputs"))
            .and_then(|v| v.as_array())
        {
            for (i, ing) in ingredients.iter().enumerate().take(9) {
                let alts = extract_ingredient_ids(ing);
                if !alts.is_empty() {
                    let count = ing
                        .get("count")
                        .and_then(|c| c.as_u64())
                        .unwrap_or(1) as u32;
                    let col = (i % 3) as i32;
                    let row = (i / 3) as i32;
                    recipe = recipe.with_slot(RecipeSlot::input_multi(alts, count, col, row));
                }
            }
        } else if let Some(ing) = value.get("ingredient").or_else(|| value.get("input")) {
            let alts = extract_ingredient_ids(ing);
            if !alts.is_empty() {
                let count = ing.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
                recipe = recipe.with_slot(RecipeSlot::input_multi(alts, count, 1, 1));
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
                            let alts = extract_ingredient_ids(ing);
                            if !alts.is_empty() {
                                recipe = recipe.with_slot(RecipeSlot::input_multi(
                                    alts,
                                    1,
                                    col as i32,
                                    row as i32,
                                ));
                            }
                        }
                    }
                }
            } else {
                for (i, (_, ing)) in key_map.iter().enumerate().take(9) {
                    let alts = extract_ingredient_ids(ing);
                    if !alts.is_empty() {
                        let col = (i % 3) as i32;
                        let row = (i / 3) as i32;
                        recipe = recipe.with_slot(RecipeSlot::input_multi(alts, 1, col, row));
                    }
                }
            }
        }

        // Suporte a `agritechtwo:durability_shapeless` (campo `tool` + `durability_per_item`)
        if let Some(tool) = value.get("tool") {
            let alts = extract_ingredient_ids(tool);
            if !alts.is_empty() {
                let dur = value
                    .get("durability_per_item")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                recipe.durability_cost = Some(dur);
                recipe.note = Some(format!("Ferramenta (-{dur} durab.)"));
                recipe = recipe.with_slot(
                    RecipeSlot::catalyst(alts[0].clone(), 1, 2, 2).with_alternatives(alts),
                );
            }
        }

        // Suporte a catalisador genérico em máquinas de mods
        if let Some(cat) = value.get("catalyst") {
            let alts = extract_ingredient_ids(cat);
            if !alts.is_empty() {
                recipe = recipe.with_slot(
                    RecipeSlot::catalyst(alts[0].clone(), 1, 2, 2).with_alternatives(alts),
                );
            }
        }

        // Se for receita customizada de mod sem nota e sem categoria vanilla, guarda o type_id
        if category == RecipeCategory::ModMachine && recipe.note.is_none() && !rtype.is_empty() {
            recipe.note = Some(rtype.to_string());
        }

        // Ignora receitas completamente vazias (ex: stubs sem input nem output)
        if !recipe.slots.is_empty() {
            self.register(recipe);
        }
        Ok(())
    }
}

fn classify_recipe_type(rtype: &str) -> RecipeCategory {
    if rtype.contains("campfire_cooking") {
        RecipeCategory::CampfireCooking
    } else if rtype.contains("blasting") {
        RecipeCategory::Blasting
    } else if rtype.contains("smoking") {
        RecipeCategory::Smoking
    } else if rtype.contains("smelting") {
        RecipeCategory::Smelting
    } else if rtype.contains("stonecutting") {
        RecipeCategory::Stonecutting
    } else if rtype.contains("smithing") {
        RecipeCategory::Smithing
    } else if rtype.contains("brewing") {
        RecipeCategory::Brewing
    } else if rtype.contains("crafting") || rtype.contains("durability_shapeless") {
        RecipeCategory::CraftingTable
    } else if !rtype.is_empty() && !rtype.starts_with("minecraft:") {
        RecipeCategory::ModMachine
    } else {
        RecipeCategory::Custom
    }
}

fn append_outputs(recipe: &mut Recipe, value: &serde_json::Value) {
    if let Some(res) = value.get("result").or_else(|| value.get("output")) {
        if let Some((out_id, count)) = extract_output_pair(res) {
            recipe.slots.push(RecipeSlot::output(out_id, count, 120, 35));
            return;
        }
    }
    if let Some(arr) = value
        .get("results")
        .or_else(|| value.get("outputs"))
        .and_then(|v| v.as_array())
    {
        for (i, entry) in arr.iter().enumerate().take(4) {
            if let Some((out_id, count)) = extract_output_pair(entry) {
                recipe
                    .slots
                    .push(RecipeSlot::output(out_id, count, 120, 35 + (i as i32) * 20));
            }
        }
    }
}

fn extract_output_pair(val: &serde_json::Value) -> Option<(String, u32)> {
    if let Some(s) = val.as_str() {
        return Some((ResourceLocation::parse(s).full_id(), 1));
    }
    let id = val
        .get("id")
        .or_else(|| val.get("item"))
        .or_else(|| val.get("fluid"))
        .and_then(|v| v.as_str())?;
    let count = val
        .get("count")
        .or_else(|| val.get("amount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as u32;
    Some((ResourceLocation::parse(id).full_id(), count))
}

fn normalize_slot_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(tag) = trimmed.strip_prefix('#') {
        format!("#{}", ResourceLocation::parse(tag).full_id())
    } else {
        ResourceLocation::parse(trimmed).full_id()
    }
}

fn extract_ingredient_ids(val: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    collect_ingredient_ids(val, &mut out);
    out
}

fn collect_ingredient_ids(val: &serde_json::Value, out: &mut Vec<String>) {
    if let Some(s) = val.as_str() {
        let norm = normalize_slot_key(s);
        if !norm.is_empty() && !out.contains(&norm) {
            out.push(norm);
        }
        return;
    }
    if let Some(arr) = val.as_array() {
        for item in arr {
            collect_ingredient_ids(item, out);
        }
        return;
    }
    if let Some(s) = val.get("item").and_then(|v| v.as_str()) {
        let norm = normalize_slot_key(s);
        if !norm.is_empty() && !out.contains(&norm) {
            out.push(norm);
        }
    } else if let Some(s) = val.get("tag").and_then(|v| v.as_str()) {
        let norm = format!("#{}", ResourceLocation::parse(s).full_id());
        if !out.contains(&norm) {
            out.push(norm);
        }
    } else if let Some(s) = val.get("id").and_then(|v| v.as_str()) {
        let norm = normalize_slot_key(s);
        if !norm.is_empty() && !out.contains(&norm) {
            out.push(norm);
        }
    } else if let Some(inner) = val.get("ingredient") {
        collect_ingredient_ids(inner, out);
    } else if let Some(children) = val.get("children").and_then(|v| v.as_array()) {
        for c in children {
            collect_ingredient_ids(c, out);
        }
    }
}
