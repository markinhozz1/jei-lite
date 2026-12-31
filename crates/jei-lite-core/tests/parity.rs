use jei_lite_core::{
    GuiExclusionArea, Ingredient, ItemGridOverlayLayout, JeiConfig, Recipe, RecipeCategory,
    RecipeRegistry, RecipeSlot, Rect, ResourceLocation, SearchEngine, SearchHistory, SlotRole,
    SortMode,
};

#[test]
fn multi_token_search_supports_mod_tag_tooltip_id_tab_or_quotes_and_aliases() {
    let mut engine = SearchEngine::new();
    engine.add_ingredient(
        Ingredient::new(ResourceLocation::new("minecraft", "iron_ingot"), "Iron Ingot")
            .with_tag("c:ingots/iron")
            .with_tooltip("Metal ingot")
            .with_creative_tab("ingredients"),
    );
    engine.add_ingredient(
        Ingredient::new(ResourceLocation::new("minecraft", "iron_sword"), "Iron Sword")
            .with_tag("minecraft:swords")
            .with_tooltip("Melee weapon")
            .with_creative_tab("combat"),
    );
    engine.add_ingredient(
        Ingredient::new(ResourceLocation::new("voidworks", "alloy_smelter"), "Alloy Smelter")
            .with_tag("c:machines")
            .with_creative_tab("redstone"),
    );
    engine.add_ingredient(
        Ingredient::new(
            ResourceLocation::new("essence_crops", "inferium_essence"),
            "Inferium Essence",
        )
        .with_tag("c:essences"),
    );

    assert_eq!(engine.search("@minecraft iron -sword").len(), 1);
    assert_eq!(
        engine.search("@minecraft iron -sword")[0].id.full_id(),
        "minecraft:iron_ingot"
    );
    assert_eq!(engine.search("#machines").len(), 1);
    assert_eq!(engine.search("$melee").len(), 1);
    assert_eq!(engine.search("&voidworks:alloy").len(), 1);
    assert_eq!(engine.search("%combat").len(), 1);
    // Aliases de mods rebrandeados
    assert_eq!(engine.search("@enderio").len(), 1);
    assert_eq!(engine.search("@mystical").len(), 1);
    // OR (`|`) e frases entre aspas
    assert_eq!(engine.search("@enderio | @mystical").len(), 2);
    assert_eq!(engine.search(r#""iron sword""#).len(), 1);
}

#[test]
fn search_history_navigates_back_and_forward() {
    let mut history = SearchHistory::new(3);
    history.push("@ae2");
    history.push("sword");
    history.push("sword"); // duplicada seguida não entra duas vezes
    history.push("#planks");
    history.push("@voidworks"); // empurra "@ae2" para fora

    assert_eq!(history.prev(), Some("@voidworks"));
    assert_eq!(history.prev(), Some("#planks"));
    assert_eq!(history.prev(), Some("sword"));
    assert_eq!(history.prev(), Some("sword")); // topo do histórico
    assert_eq!(history.next(), Some("#planks"));
    assert_eq!(history.next(), Some("@voidworks"));
    assert_eq!(history.next(), Some(""));
}

#[test]
fn recipe_registry_indexes_r_and_u_lookups_and_fuel_compost() {
    let mut reg = RecipeRegistry::new();
    let recipe = Recipe::new(
        ResourceLocation::new("minecraft", "iron_sword"),
        RecipeCategory::CraftingTable,
    )
    .with_slot(RecipeSlot::input("minecraft:iron_ingot", 2, 1, 0))
    .with_slot(RecipeSlot::input("minecraft:stick", 1, 1, 2))
    .with_slot(RecipeSlot::output("minecraft:iron_sword", 1, 120, 35));
    reg.register(recipe);
    reg.register_fuel("minecraft:coal", 1600);
    reg.register_compost("minecraft:wheat_seeds", 0.3);

    assert_eq!(reg.recipes_for_output("minecraft:iron_sword").len(), 1);
    assert_eq!(reg.uses_of_input("iron_ingot").len(), 1);

    let fuel_uses = reg.uses_of_input("minecraft:coal");
    assert_eq!(fuel_uses.len(), 1);
    assert_eq!(fuel_uses[0].category, RecipeCategory::Fuel);
    assert_eq!(fuel_uses[0].cooking_time, Some(1600));

    let compost_uses = reg.uses_of_input("minecraft:wheat_seeds");
    assert_eq!(compost_uses.len(), 1);
    assert_eq!(compost_uses[0].category, RecipeCategory::Composting);
}

#[test]
fn vanilla_and_mod_json_recipe_loader_parses_all_key_types() {
    let mut reg = RecipeRegistry::new();

    // Smelting com tempo e XP
    let smelting = r#"{
        "type": "minecraft:smelting",
        "ingredient": { "item": "minecraft:raw_iron" },
        "result": { "id": "minecraft:iron_ingot", "count": 1 },
        "cookingtime": 200,
        "experience": 0.7
    }"#;
    reg.load_vanilla_json("minecraft:iron_ingot_from_smelting_raw_iron", smelting)
        .unwrap();
    let r = reg.recipes_for_output("minecraft:iron_ingot");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].category, RecipeCategory::Smelting);
    assert_eq!(r[0].cooking_time, Some(200));

    // Campfire cooking (farmersdelight / cobblemon)
    let campfire = r#"{
        "type": "minecraft:campfire_cooking",
        "ingredient": "minecraft:beef",
        "result": { "id": "minecraft:cooked_beef" },
        "cookingtime": 600
    }"#;
    reg.load_vanilla_json("minecraft:cooked_beef_campfire", campfire)
        .unwrap();
    assert_eq!(
        reg.recipes_for_output("minecraft:cooked_beef")[0].category,
        RecipeCategory::CampfireCooking
    );

    // Smithing transform (cobblemon / sophisticatedbackpacks / ae2)
    let smithing = r#"{
        "type": "minecraft:smithing_transform",
        "template": "minecraft:netherite_upgrade_smithing_template",
        "base": "minecraft:diamond_pickaxe",
        "addition": "minecraft:netherite_ingot",
        "result": { "id": "minecraft:netherite_pickaxe" }
    }"#;
    reg.load_vanilla_json("minecraft:netherite_pickaxe_smithing", smithing)
        .unwrap();
    let sp = reg.recipes_for_output("minecraft:netherite_pickaxe");
    assert_eq!(sp[0].category, RecipeCategory::Smithing);
    assert_eq!(sp[0].slots.len(), 4);

    // Agritech durability_shapeless
    let durability = r##"{
        "type": "agritechtwo:durability_shapeless",
        "durability_per_item": 1,
        "ingredients": ["minecraft:coarse_dirt"],
        "result": { "id": "minecraft:farmland" },
        "tool": "#minecraft:hoes"
    }"##;
    reg.load_vanilla_json("agritechtwo:coarse_dirt_to_farmland", durability)
        .unwrap();
    let farm = reg.recipes_for_output("minecraft:farmland");
    assert_eq!(farm.len(), 1);
    assert_eq!(farm[0].durability_cost, Some(1));
    assert!(farm[0].slots.iter().any(|s| s.role == SlotRole::Catalyst));

    // Crafting transmute (sophisticatedbackpacks)
    let transmute = r#"{
        "type": "minecraft:crafting_transmute",
        "input": "sophisticatedbackpacks:backpack",
        "material": "minecraft:iron_block",
        "result": { "id": "sophisticatedbackpacks:iron_backpack" }
    }"#;
    reg.load_vanilla_json("sophisticatedbackpacks:iron_backpack", transmute)
        .unwrap();
    assert_eq!(
        reg.recipes_for_output("sophisticatedbackpacks:iron_backpack")
            .len(),
        1
    );

    // Receita genérica de máquina de mod
    let custom = r#"{
        "type": "ae2:inscriber",
        "inputs": [{"item": "ae2:silicon"}, {"item": "minecraft:redstone"}],
        "outputs": [{"id": "ae2:printed_silicon", "count": 1}]
    }"#;
    reg.load_vanilla_json("ae2:inscriber/printed_silicon", custom)
        .unwrap();
    let inc = reg.recipes_for_output("ae2:printed_silicon");
    assert_eq!(inc.len(), 1);
    assert_eq!(inc[0].category, RecipeCategory::ModMachine);

    // Contagem por mod
    assert!(reg.counts_by_mod().get("ae2").copied().unwrap_or(0) >= 1);
    assert!(reg.counts_by_mod().get("agritechtwo").copied().unwrap_or(0) >= 1);
}

#[test]
fn config_roundtrips_bookmarks_hidden_and_sort_mode() {
    let mut cfg = JeiConfig::default();
    assert!(cfg.toggle_bookmark("minecraft:diamond"));
    assert!(cfg.is_bookmarked("minecraft:diamond"));
    assert!(!cfg.toggle_bookmark("minecraft:diamond"));
    cfg.toggle_bookmark("ae2:controller");
    cfg.toggle_hidden("minecraft:barrier");
    cfg.sort_mode = SortMode::ModId;

    let json = cfg.to_json().unwrap();
    let restored = JeiConfig::from_json(&json).unwrap();
    assert_eq!(restored.bookmarks, vec!["ae2:controller"]);
    assert!(restored.hidden_items.contains("minecraft:barrier"));
    assert_eq!(restored.sort_mode, SortMode::ModId);
}

#[test]
fn layout_respects_gui_exclusion_areas() {
    let bounds = Rect::new(0, 0, 54, 54);
    let mut exclusions = GuiExclusionArea::default();
    exclusions.push(Rect::new(0, 0, 18, 18));

    let layout = ItemGridOverlayLayout::compute(bounds, 18, &exclusions);
    assert_eq!(layout.columns, 3);
    assert_eq!(layout.rows, 3);
    assert_eq!(layout.page_capacity(&exclusions), 8);
    assert_eq!(layout.visible_slots(&exclusions).len(), 8);
}
