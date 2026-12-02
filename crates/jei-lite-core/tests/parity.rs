use jei_lite_core::{
    GuiExclusionArea, Ingredient, ItemGridOverlayLayout, Recipe, RecipeCategory, RecipeRegistry,
    RecipeSlot, Rect, ResourceLocation, SearchEngine,
};

#[test]
fn multi_token_search_supports_mod_tag_tooltip_and_exclusion() {
    let mut engine = SearchEngine::new();
    engine.add_ingredient(
        Ingredient::new(ResourceLocation::new("minecraft", "iron_ingot"), "Iron Ingot")
            .with_tag("c:ingots/iron")
            .with_tooltip("Metal ingot"),
    );
    engine.add_ingredient(
        Ingredient::new(ResourceLocation::new("minecraft", "iron_sword"), "Iron Sword")
            .with_tag("minecraft:swords")
            .with_tooltip("Melee weapon"),
    );
    engine.add_ingredient(
        Ingredient::new(ResourceLocation::new("create_lite", "iron_sheet"), "Iron Sheet")
            .with_tag("c:plates/iron"),
    );

    assert_eq!(engine.search("@minecraft iron -sword").len(), 1);
    assert_eq!(
        engine.search("@minecraft iron -sword")[0].id.full_id(),
        "minecraft:iron_ingot"
    );
    assert_eq!(engine.search("#plates").len(), 1);
    assert_eq!(engine.search("$melee").len(), 1);
}

#[test]
fn recipe_registry_indexes_r_and_u_lookups() {
    let mut reg = RecipeRegistry::new();
    let recipe = Recipe::new(
        ResourceLocation::new("minecraft", "iron_sword"),
        RecipeCategory::CraftingTable,
    )
    .with_slot(RecipeSlot::input("minecraft:iron_ingot", 2, 18, 18))
    .with_slot(RecipeSlot::input("minecraft:stick", 1, 18, 36))
    .with_slot(RecipeSlot::output("minecraft:iron_sword", 1, 112, 27));
    reg.register(recipe);

    let r = reg.recipes_for_output("minecraft:iron_sword");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id.path, "iron_sword");

    let u = reg.uses_of_input("iron_ingot");
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].id.path, "iron_sword");
}

#[test]
fn vanilla_json_recipe_loader_parses_crafting_and_smelting() {
    let mut reg = RecipeRegistry::new();
    let smelting = r#"{
        "type": "minecraft:smelting",
        "ingredient": { "item": "minecraft:raw_iron" },
        "result": { "id": "minecraft:iron_ingot", "count": 1 }
    }"#;
    reg.load_vanilla_json("minecraft:iron_ingot_from_smelting_raw_iron", smelting)
        .unwrap();

    let r = reg.recipes_for_output("minecraft:iron_ingot");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].category, RecipeCategory::Smelting);
    assert_eq!(reg.uses_of_input("minecraft:raw_iron").len(), 1);

    let shaped = r#"{
        "type": "minecraft:crafting_shaped",
        "pattern": [" X ", " X ", " S "],
        "key": { "X": "minecraft:iron_ingot", "S": "minecraft:stick" },
        "result": { "id": "minecraft:iron_sword", "count": 1 }
    }"#;
    reg.load_vanilla_json("minecraft:iron_sword", shaped)
        .unwrap();
    let sword = reg.recipes_for_output("minecraft:iron_sword");
    assert_eq!(sword.len(), 1);
    let inputs: Vec<(i32, i32, &str)> = sword[0]
        .slots
        .iter()
        .filter(|s| s.role == jei_lite_core::SlotRole::Input)
        .map(|s| (s.x, s.y, s.item_id.as_str()))
        .collect();
    assert_eq!(
        inputs,
        vec![
            (1, 0, "minecraft:iron_ingot"),
            (1, 1, "minecraft:iron_ingot"),
            (1, 2, "minecraft:stick"),
        ]
    );
}

#[test]
fn layout_respects_gui_exclusion_areas() {
    let bounds = Rect::new(0, 0, 54, 54); // 3x3 slots de 18px = 9 slots
    let mut exclusions = GuiExclusionArea::default();
    exclusions.zones.push(Rect::new(0, 0, 18, 18)); // bloqueia 1 slot no canto

    let layout = ItemGridOverlayLayout::compute(bounds, 18, &exclusions);
    assert_eq!(layout.columns, 3);
    assert_eq!(layout.rows, 3);
    assert_eq!(layout.page_capacity(&exclusions), 8);
}
