//! Camada WASM do JEI Lite 0.2.0 para o Horizon `7ec3f5b`.
//!
//! Principais recursos e integrações com outros mods:
//! - Descoberta dinâmica de **todos** os tipos de receita registrados via `host.recipe_types()`
//!   (vanilla + mods: AE2, ExtendedAE, Agritech Two, Voidworks/EnderIO, Farmer's Delight,
//!   Essence Crops/Mystical, Apiaryworks/Productive Bees, Cobblemon, Sophisticated Backpacks, etc.).
//! - Categorias de **Combustível** (`item_burn_time`) e **Compostagem** (`item_compost_chance`).
//! - Painel lateral direito respeitando `host.screen_exclusion()` (recipe book, efeitos, abas criativas e mods).
//! - Painel esquerdo de **Bookmarks (Favoritos)** persistido em `host.data_files()` (tecla `A`).
//! - **Busca estilo JEI original**: `@mod` (com aliases de mods rebrandeados), `#tag`, `$tooltip`,
//!   `&id`, `%tab`, `-exclusão`, `|` OR, `"aspas"` e histórico de busca (`Alt+↑/↓`).
//! - **Popup de Receitas/Usos** com abas por categoria, histórico (`Backspace`), rotação animada
//!   de ingredientes de tags/listas, layouts dedicados (Bancada, Fornalha/Fogueira, Ferraria,
//!   Cortador, Combustível, Compostagem e Máquinas de Mods), clique em cadeia (`R`/`U`) e
//!   botão `[+]` via `host.transfer_recipe_id`.
//! - **Configuração inline** (engrenagem), **Edit Mode / Ocultar Itens** (`Ctrl+Clique`) e
//!   **Cheat Mode** (criativo via `host.give`, desligado por padrão).
//! - Comandos: `/jei status|search|recipe|uses|mods`.

use jei_lite_core::{
    pretty_mod_name, Ingredient, JeiConfig, Recipe, RecipeCategory, RecipeRegistry,
    ResourceLocation, SearchEngine, SearchHistory, SlotRole, SortMode,
};
use mod_api::{
    BlockEntityPart, BlockEntityTickReply, BlockPart, BlocksEvent, ClientHost, ClientTickPostEvent,
    Command, CommandArgumentValue, Compound, ConfigPath, Flow, Hooks, InteractionResult, ItemKey,
    ItemStack, ItemsEvent, RegisterCommandsEvent, Registrar, RegistrationContext, RenderShape,
    RunModCommandEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    ScreenView, ServerHost, Tag, TagsUpdateCause, TagsUpdatedEvent, Text, UseItemOnEvent,
    UseWithoutItemEvent,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

const CONFIG_FILE: &str = "config.json";
const SLOT: f32 = 18.0;
const MAX_VISIBLE_TABS: usize = 6;

#[derive(Default)]
struct Mod;

struct IndexBlock;

#[derive(Default)]
struct JeiServerState {
    registry: RecipeRegistry,
    search: SearchEngine,
    recipe_types: Vec<String>,
}

#[derive(Clone, Debug)]
struct ClientItem {
    key: ItemKey,
    full_id: String,
    namespace: String,
    mod_name: String,
    display_name: String,
    creative_order: usize,
}

#[derive(Clone, Debug)]
struct CategoryGroup {
    category: RecipeCategory,
    recipes: Vec<Recipe>,
}

#[derive(Clone, Debug)]
struct RecipePopup {
    title: String,
    item_id: String,
    uses: bool,
    groups: Vec<CategoryGroup>,
    tab_index: usize,
    recipe_index: usize,
}

impl RecipePopup {
    fn from_recipes(item_id: &str, uses: bool, recipes: Vec<Recipe>) -> Self {
        let mut by_cat: BTreeMap<RecipeCategory, Vec<Recipe>> = BTreeMap::new();
        for r in recipes {
            by_cat.entry(r.category).or_default().push(r);
        }
        let groups: Vec<CategoryGroup> = by_cat
            .into_iter()
            .map(|(category, recipes)| CategoryGroup { category, recipes })
            .collect();
        let loc = ResourceLocation::parse(item_id);
        let label = if uses { "Usos" } else { "Receitas" };
        Self {
            title: format!("{label}: {}", pretty_item_name(&loc.path)),
            item_id: item_id.to_string(),
            uses,
            groups,
            tab_index: 0,
            recipe_index: 0,
        }
    }

    fn current_group(&self) -> Option<&CategoryGroup> {
        self.groups.get(self.tab_index)
    }

    fn current_recipe(&self) -> Option<&Recipe> {
        let g = self.current_group()?;
        g.recipes.get(self.recipe_index.min(g.recipes.len().saturating_sub(1)))
    }
}

struct JeiClientUi {
    items: Vec<ClientItem>,
    by_id: BTreeMap<String, ItemKey>,
    names_by_id: BTreeMap<String, String>,
    search_engine: SearchEngine,
    history: SearchHistory,
    config: JeiConfig,
    config_loaded: bool,
    config_open: bool,
    query: String,
    search_focused: bool,
    page: usize,
    bookmark_page: usize,
    popup: Option<RecipePopup>,
    popup_history: Vec<RecipePopup>,
    pending_transfer: Option<(String, bool)>,
    pending_give: Option<(ItemKey, u32)>,
    last_gui_size: [f32; 2],
    cycle_tick: u64,
    ticks_accum: u64,
    local_registry: Option<RecipeRegistry>,
}

impl Default for JeiClientUi {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            by_id: BTreeMap::new(),
            names_by_id: BTreeMap::new(),
            search_engine: SearchEngine::new(),
            history: SearchHistory::new(24),
            config: JeiConfig::default(),
            config_loaded: false,
            config_open: false,
            query: String::new(),
            search_focused: false,
            page: 0,
            bookmark_page: 0,
            popup: None,
            popup_history: Vec::new(),
            pending_transfer: None,
            pending_give: None,
            last_gui_size: [480.0, 270.0],
            cycle_tick: 0,
            ticks_accum: 0,
            local_registry: None,
        }
    }
}

static SERVER_STATE: Mutex<Option<JeiServerState>> = Mutex::new(None);
static CLIENT_UI: Mutex<Option<JeiClientUi>> = Mutex::new(None);

fn with_server_state<R>(host: &dyn ServerHost, f: impl FnOnce(&mut JeiServerState) -> R) -> R {
    let mut guard = SERVER_STATE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let state = guard.get_or_insert_with(|| build_server_state(host));
    f(state)
}

fn index_all_recipes(host: &dyn mod_api::Host) -> (RecipeRegistry, Vec<String>) {
    let mut registry = RecipeRegistry::new();
    let mut recipe_types: Vec<String> = host.recipe_types().iter().cloned().collect();

    // Garante que todos os tipos vanilla principais sejam consultados mesmo se recipe_types vier parcial.
    for fallback in [
        "minecraft:crafting",
        "minecraft:smelting",
        "minecraft:blasting",
        "minecraft:smoking",
        "minecraft:campfire_cooking",
        "minecraft:stonecutting",
        "minecraft:smithing",
    ] {
        if !recipe_types.iter().any(|t| t == fallback) {
            recipe_types.push(fallback.to_string());
        }
    }

    for recipe_type in &recipe_types {
        for recipe in host.recipes_of_type(recipe_type).iter() {
            let _ = registry.load_vanilla_json(&recipe.id, &recipe.json.to_string());
        }
    }

    // Indexa combustíveis e compostáveis de todos os itens (vanilla e mods).
    for key in host.item_keys() {
        let full_id = key.id(host);
        if full_id == "minecraft:air" || full_id.is_empty() {
            continue;
        }
        if let Some(burn) = host.item_burn_time(key) {
            if burn > 0 {
                registry.register_fuel(&full_id, burn);
            }
        }
        if let Some(chance) = host.item_compost_chance(key) {
            if chance > 0.0 {
                registry.register_compost(&full_id, chance);
            }
        }
    }

    (registry, recipe_types)
}

fn build_server_state(host: &dyn ServerHost) -> JeiServerState {
    let (registry, recipe_types) = index_all_recipes(host);
    let mut seen_items = BTreeSet::new();
    let mut search = SearchEngine::new();

    for item_id in registry.indexed_item_ids() {
        if seen_items.insert(item_id.clone()) {
            let loc = ResourceLocation::parse(&item_id);
            let display = pretty_item_name(&loc.path);
            search.add_ingredient(Ingredient::new(loc, display));
        }
    }

    JeiServerState {
        registry,
        search,
        recipe_types,
    }
}

fn load_config(host: &dyn ClientHost) -> JeiConfig {
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return JeiConfig::default();
    };
    let Ok(bytes) = host.data_files().read(&path) else {
        return JeiConfig::default();
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return JeiConfig::default();
    };
    JeiConfig::from_json(text).unwrap_or_default()
}

fn save_config(host: &dyn ClientHost, config: &JeiConfig) {
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return;
    };
    if let Ok(json) = config.to_json() {
        let _ = host.data_files().write(&path, json.as_bytes());
    }
}

fn with_client_ui<R>(host: &dyn ClientHost, f: impl FnOnce(&mut JeiClientUi) -> R) -> R {
    let mut guard = CLIENT_UI
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let ui = guard.get_or_insert_with(|| build_client_ui(host));
    if ui.items.is_empty() {
        *ui = build_client_ui(host);
    } else if !ui.config_loaded {
        ui.config = load_config(host);
        ui.config_loaded = true;
    }
    f(ui)
}

fn build_client_ui(host: &dyn ClientHost) -> JeiClientUi {
    let config = load_config(host);
    let mut items = Vec::new();
    let mut by_id = BTreeMap::new();
    let mut names_by_id = BTreeMap::new();
    let mut search_engine = SearchEngine::new();
    let mut seen = BTreeSet::new();
    let mut order_idx = 0usize;

    // 1. Primeiro respeita a ordem do catálogo criativo (quando disponível).
    for stack in host.creative_search_items() {
        let key = stack.item();
        let full_id = key.id(host);
        if full_id == "minecraft:air" || full_id.is_empty() || !seen.insert(full_id.clone()) {
            continue;
        }
        let loc = ResourceLocation::parse(&full_id);
        let raw_name = host.hover_name(&stack);
        let display_name = if raw_name.trim().is_empty() {
            pretty_item_name(&loc.path)
        } else {
            raw_name
        };
        let mod_name = pretty_mod_name(&loc.namespace);
        let mut ing = Ingredient::new(loc.clone(), display_name.clone())
            .with_mod_name(mod_name.clone());
        if host.item_burn_time(key).unwrap_or(0) > 0 {
            ing = ing.with_tag("jei_lite:fuel").with_tooltip("Combustível");
        }
        if host.item_compost_chance(key).unwrap_or(0.0) > 0.0 {
            ing = ing
                .with_tag("jei_lite:compostable")
                .with_tooltip("Compostável");
        }
        by_id.insert(full_id.clone(), key);
        names_by_id.insert(full_id.clone(), display_name.clone());
        search_engine.add_ingredient(ing);
        items.push(ClientItem {
            key,
            full_id,
            namespace: loc.namespace,
            mod_name,
            display_name,
            creative_order: order_idx,
        });
        order_idx += 1;
    }

    // 2. Completa com qualquer item registrado que não esteja no catálogo criativo.
    for key in host.item_keys() {
        let full_id = key.id(host);
        if full_id == "minecraft:air" || full_id.is_empty() || !seen.insert(full_id.clone()) {
            continue;
        }
        let loc = ResourceLocation::parse(&full_id);
        let display_name = ItemStack::new(key, 1)
            .map(|s| host.hover_name(&s))
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| pretty_item_name(&loc.path));
        let mod_name = pretty_mod_name(&loc.namespace);
        let mut ing = Ingredient::new(loc.clone(), display_name.clone())
            .with_mod_name(mod_name.clone());
        if host.item_burn_time(key).unwrap_or(0) > 0 {
            ing = ing.with_tag("jei_lite:fuel").with_tooltip("Combustível");
        }
        if host.item_compost_chance(key).unwrap_or(0.0) > 0.0 {
            ing = ing
                .with_tag("jei_lite:compostable")
                .with_tooltip("Compostável");
        }
        by_id.insert(full_id.clone(), key);
        names_by_id.insert(full_id.clone(), display_name.clone());
        search_engine.add_ingredient(ing);
        items.push(ClientItem {
            key,
            full_id,
            namespace: loc.namespace,
            mod_name,
            display_name,
            creative_order: order_idx,
        });
        order_idx += 1;
    }

    // Índice local de receitas no cliente (fallback para multiplayer / servidor dedicado).
    let (local_reg, _) = index_all_recipes(host);

    JeiClientUi {
        items,
        by_id,
        names_by_id,
        search_engine,
        history: SearchHistory::new(24),
        config,
        config_loaded: true,
        config_open: false,
        query: String::new(),
        search_focused: false,
        page: 0,
        bookmark_page: 0,
        popup: None,
        popup_history: Vec::new(),
        pending_transfer: None,
        pending_give: None,
        last_gui_size: [480.0, 270.0],
        cycle_tick: 0,
        ticks_accum: 0,
        local_registry: Some(local_reg),
    }
}

fn resolve_preview_key(by_id: &BTreeMap<String, ItemKey>, item_or_tag: &str) -> Option<ItemKey> {
    if let Some(&k) = by_id.get(item_or_tag) {
        return Some(k);
    }
    let clean = item_or_tag.trim_start_matches('#');
    let fallback = match clean {
        "minecraft:planks" => "minecraft:oak_planks",
        "minecraft:logs" | "minecraft:logs_that_burn" => "minecraft:oak_log",
        "minecraft:stone_crafting_materials" | "minecraft:stone_tool_materials" => {
            "minecraft:cobblestone"
        }
        "minecraft:coals" => "minecraft:coal",
        "minecraft:wool" => "minecraft:white_wool",
        "minecraft:wooden_slabs" => "minecraft:oak_slab",
        "minecraft:wooden_fences" => "minecraft:oak_fence",
        "minecraft:hoes" => "minecraft:iron_hoe",
        "minecraft:pickaxes" => "minecraft:iron_pickaxe",
        "minecraft:axes" => "minecraft:iron_axe",
        "minecraft:shovels" => "minecraft:iron_shovel",
        "minecraft:swords" => "minecraft:iron_sword",
        "minecraft:sand" => "minecraft:sand",
        "c:ingots/iron" => "minecraft:iron_ingot",
        "c:ingots/gold" => "minecraft:gold_ingot",
        "c:ingots/copper" => "minecraft:copper_ingot",
        "c:gems/diamond" => "minecraft:diamond",
        "c:gems/emerald" => "minecraft:emerald",
        "c:dusts/redstone" => "minecraft:redstone",
        "c:glass_blocks" => "minecraft:glass",
        _ => clean,
    };
    by_id.get(fallback).copied()
}

fn pretty_item_name(path: &str) -> String {
    path.split(['_', '/'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_jei_screen(screen: &ScreenView<'_>) -> bool {
    // Suporta inventário, criativo e QUALQUER tela de container / máquina de mod.
    matches!(screen.id, "inventory" | "creative") || screen.menu.is_some()
}

fn screen_has_crafting_or_menu(screen: &ScreenView<'_>) -> bool {
    screen.menu.is_some() || screen.id == "inventory"
}

#[derive(Clone, Copy)]
struct PanelMetrics {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    grid_x: f32,
    grid_y: f32,
    cols: usize,
    rows: usize,
    prev_btn: [f32; 4],
    next_btn: [f32; 4],
    search_box: [f32; 4],
    clear_btn: [f32; 4],
    config_btn: [f32; 4],
}

#[derive(Clone, Copy)]
struct BookmarkMetrics {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    grid_x: f32,
    grid_y: f32,
    cols: usize,
    rows: usize,
    prev_btn: [f32; 4],
    next_btn: [f32; 4],
}

fn compute_panel(
    screen: &ScreenView<'_>,
    gui_size: [f32; 2],
    exclusions: &[[f32; 4]],
) -> Option<PanelMetrics> {
    let [gw, gh] = gui_size;
    let [sx, _sy, sw, _sh] = screen.rect;
    let mut left_edge = (sx + sw + 8.0).max(gw * 0.5 + 90.0);

    // Respeita áreas de exclusão à direita da tela (efeitos, abas, painéis de mods).
    for ex in exclusions {
        if ex[2] > 0.0 && ex[3] > 0.0 && ex[0] >= sx + sw - 4.0 && ex[0] < gw * 0.82 {
            left_edge = left_edge.max(ex[0] + ex[2] + 4.0);
        }
    }

    let avail_w = gw - left_edge - 6.0;
    if avail_w < SLOT * 2.0 + 8.0 || gh < 90.0 {
        return None;
    }
    let cols = ((avail_w - 8.0) / SLOT).floor().max(1.0) as usize;
    let w = (cols as f32) * SLOT + 8.0;
    let x = gw - w - 6.0;
    let y = 6.0;
    let h = gh - 12.0;

    let header_h = 18.0;
    let footer_h = 20.0;
    let grid_y = y + header_h + 2.0;
    let grid_h = (h - header_h - footer_h - 6.0).max(SLOT);
    let rows = (grid_h / SLOT).floor().max(1.0) as usize;
    let grid_x = x + 4.0;

    let prev_btn = [x + 4.0, y + 3.0, 14.0, 14.0];
    let next_btn = [x + w - 18.0, y + 3.0, 14.0, 14.0];
    let config_btn = [x + w - 18.0, y + h - 18.0, 14.0, 14.0];
    let clear_btn = [x + w - 32.0, y + h - 18.0, 12.0, 14.0];
    let search_box = [x + 4.0, y + h - 18.0, (w - 38.0).max(24.0), 14.0];

    Some(PanelMetrics {
        x,
        y,
        w,
        h,
        grid_x,
        grid_y,
        cols,
        rows,
        prev_btn,
        next_btn,
        search_box,
        clear_btn,
        config_btn,
    })
}

fn compute_bookmarks(
    screen: &ScreenView<'_>,
    gui_size: [f32; 2],
    exclusions: &[[f32; 4]],
) -> Option<BookmarkMetrics> {
    let [_gw, gh] = gui_size;
    let [sx, _sy, _sw, _sh] = screen.rect;
    let mut right_edge = sx - 8.0;

    // Respeita áreas de exclusão à esquerda (recipe book, painéis de mods).
    for ex in exclusions {
        if ex[2] > 0.0 && ex[3] > 0.0 && ex[0] + ex[2] <= sx + 4.0 {
            right_edge = right_edge.min(ex[0] - 4.0);
        }
    }

    let avail_w = right_edge - 6.0;
    if avail_w < SLOT * 2.0 + 8.0 || gh < 90.0 {
        return None;
    }
    let cols = ((avail_w - 8.0) / SLOT).floor().clamp(1.0, 5.0) as usize;
    let w = (cols as f32) * SLOT + 8.0;
    let x = 6.0;
    let y = 6.0;
    let h = gh - 12.0;
    let header_h = 18.0;
    let grid_y = y + header_h + 2.0;
    let grid_h = (h - header_h - 10.0).max(SLOT);
    let rows = (grid_h / SLOT).floor().max(1.0) as usize;

    Some(BookmarkMetrics {
        x,
        y,
        w,
        h,
        grid_x: x + 4.0,
        grid_y,
        cols,
        rows,
        prev_btn: [x + 4.0, y + 3.0, 14.0, 14.0],
        next_btn: [x + w - 18.0, y + 3.0, 14.0, 14.0],
    })
}

fn point_in(rect: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= rect[0]
        && p[0] <= rect[0] + rect[2]
        && p[1] >= rect[1]
        && p[1] <= rect[1] + rect[3]
}

fn filtered_items(ui: &JeiClientUi) -> Vec<&ClientItem> {
    let mut list: Vec<&ClientItem> = if ui.query.trim().is_empty() {
        ui.items.iter().collect()
    } else {
        let matched_ids: BTreeSet<String> = ui
            .search_engine
            .search(&ui.query)
            .into_iter()
            .map(|ing| ing.id.full_id())
            .collect();
        ui.items
            .iter()
            .filter(|item| matched_ids.contains(&item.full_id))
            .collect()
    };

    if !ui.config.edit_mode && !ui.config.hidden_items.is_empty() {
        list.retain(|item| !ui.config.hidden_items.contains(&item.full_id));
    }

    match ui.config.sort_mode {
        SortMode::Creative => list.sort_by_key(|i| i.creative_order),
        SortMode::Name => list.sort_by(|a, b| a.display_name.cmp(&b.display_name)),
        SortMode::ModId => list.sort_by(|a, b| {
            a.namespace
                .cmp(&b.namespace)
                .then_with(|| a.display_name.cmp(&b.display_name))
        }),
    }
    list
}

fn hovered_jei_item<'a>(
    ui: &'a JeiClientUi,
    panel: &PanelMetrics,
    mouse: [f32; 2],
) -> Option<&'a ClientItem> {
    let items = filtered_items(ui);
    let per_page = (panel.cols * panel.rows).max(1);
    let total_pages = items.len().div_ceil(per_page).max(1);
    let page = ui.page.min(total_pages - 1);
    let start = page * per_page;

    for idx in 0..per_page {
        let Some(item) = items.get(start + idx) else {
            break;
        };
        let col = idx % panel.cols;
        let row = idx / panel.cols;
        let slot_rect = [
            panel.grid_x + (col as f32) * SLOT,
            panel.grid_y + (row as f32) * SLOT,
            SLOT,
            SLOT,
        ];
        if point_in(slot_rect, mouse) {
            return Some(*item);
        }
    }
    None
}

fn hovered_bookmark_id(
    ui: &JeiClientUi,
    bm: &BookmarkMetrics,
    mouse: [f32; 2],
) -> Option<String> {
    let per_page = (bm.cols * bm.rows).max(1);
    let total_pages = ui.config.bookmarks.len().div_ceil(per_page).max(1);
    let page = ui.bookmark_page.min(total_pages - 1);
    let start = page * per_page;

    for idx in 0..per_page {
        let Some(id) = ui.config.bookmarks.get(start + idx) else {
            break;
        };
        let col = idx % bm.cols;
        let row = idx / bm.cols;
        let slot_rect = [
            bm.grid_x + (col as f32) * SLOT,
            bm.grid_y + (row as f32) * SLOT,
            SLOT,
            SLOT,
        ];
        if point_in(slot_rect, mouse) {
            return Some(id.clone());
        }
    }
    None
}

fn lookup_recipes(ui: &JeiClientUi, item_id: &str, uses: bool) -> Vec<Recipe> {
    let server_res = {
        let guard = SERVER_STATE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.as_ref().map(|state| {
            let list = if uses {
                state.registry.uses_of_input(item_id)
            } else {
                state.registry.recipes_for_output(item_id)
            };
            list.into_iter().cloned().collect::<Vec<_>>()
        })
    };
    if let Some(list) = server_res {
        if !list.is_empty() {
            return list;
        }
    }
    if let Some(local) = &ui.local_registry {
        let list = if uses {
            local.uses_of_input(item_id)
        } else {
            local.recipes_for_output(item_id)
        };
        return list.into_iter().cloned().collect();
    }
    Vec::new()
}

fn open_recipe_popup(ui: &mut JeiClientUi, item_id: &str, uses: bool, push_history: bool) {
    if push_history {
        if let Some(prev) = ui.popup.take() {
            ui.popup_history.push(prev);
            if ui.popup_history.len() > 16 {
                ui.popup_history.remove(0);
            }
        }
    }
    let recipes = lookup_recipes(ui, item_id, uses);
    ui.popup = Some(RecipePopup::from_recipes(item_id, uses, recipes));
    ui.config_open = false;
}

fn popup_rect(gui_size: [f32; 2]) -> [f32; 4] {
    let w = 232.0;
    let h = 140.0;
    [(gui_size[0] - w) * 0.5, (gui_size[1] - h) * 0.5, w, h]
}

fn popup_back_btn(pr: [f32; 4]) -> [f32; 4] {
    [pr[0] + 6.0, pr[1] + 4.0, 14.0, 12.0]
}

fn popup_close_btn(pr: [f32; 4]) -> [f32; 4] {
    [pr[0] + pr[2] - 16.0, pr[1] + 4.0, 12.0, 12.0]
}

fn popup_transfer_btn(pr: [f32; 4]) -> [f32; 4] {
    [pr[0] + pr[2] - 24.0, pr[1] + pr[3] - 22.0, 18.0, 16.0]
}

fn popup_prev_btn(pr: [f32; 4]) -> [f32; 4] {
    [pr[0] + 6.0, pr[1] + pr[3] - 20.0, 14.0, 14.0]
}

fn popup_next_btn(pr: [f32; 4]) -> [f32; 4] {
    [pr[0] + 24.0, pr[1] + pr[3] - 20.0, 14.0, 14.0]
}

fn config_rect(gui_size: [f32; 2]) -> [f32; 4] {
    let w = 186.0;
    let h = 146.0;
    [(gui_size[0] - w) * 0.5, (gui_size[1] - h) * 0.5, w, h]
}

fn config_row_rect(cr: [f32; 4], row: usize) -> [f32; 4] {
    [cr[0] + 8.0, cr[1] + 22.0 + (row as f32) * 15.0, cr[2] - 16.0, 13.0]
}

fn item_tooltip_lines(ui: &JeiClientUi, full_id: &str, display_name: &str) -> Vec<Text> {
    let loc = ResourceLocation::parse(full_id);
    let mut lines = vec![Text::literal(display_name.to_string())];
    if ui.config.show_item_id {
        lines.push(Text::literal(format!("§8{full_id}")));
    }
    if ui.config.show_mod_name {
        lines.push(Text::literal(format!("§9§o{}", pretty_mod_name(&loc.namespace))));
    }
    if ui.config.edit_mode {
        let hidden = ui.config.hidden_items.contains(full_id);
        lines.push(Text::literal(if hidden {
            "§eClique: mostrar item novamente"
        } else {
            "§cClique: ocultar item"
        }));
    } else if ui.config.cheat_mode {
        lines.push(Text::literal("§6Cheat: Esq=1 | Shift+Esq=64 | Dir=Usos"));
    } else {
        let bm = if ui.config.is_bookmarked(full_id) {
            "§e★ Favorito (A)"
        } else {
            "§7A: Favoritar"
        };
        lines.push(Text::literal(format!("§7Esq/R: Receitas | Dir/U: Usos | {bm}")));
    }
    lines
}

fn draw_recipe_slot(
    event: &mut ScreenRenderPostEvent<'_>,
    by_id: &BTreeMap<String, ItemKey>,
    rect: [f32; 4],
    item_id: &str,
    count: u32,
    border: u32,
) {
    event
        .draw
        .fill([rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0], border);
    event.draw.fill(rect, 0xFF262630);
    if let Some(k) = resolve_preview_key(by_id, item_id) {
        let _ = event.draw.item(k, [rect[0] + 1.0, rect[1] + 1.0], 16.0);
    }
    if count > 1 {
        let txt = count.to_string();
        let tw = event.draw.text_width(&txt);
        event.draw.text(
            &txt,
            [rect[0] + rect[2] - tw, rect[1] + rect[3] - 8.0],
            0xFFFFFFFF,
            true,
        );
    }
}

/// Retorna todos os slots visíveis da receita atual com suas coordenadas na tela.
fn layout_recipe_slots(pr: [f32; 4], recipe: &Recipe) -> Vec<([f32; 4], usize)> {
    let mut out = Vec::new();
    let gx0 = pr[0] + 18.0;
    let gy0 = pr[1] + 46.0;

    if recipe.category.is_furnace_like() {
        let mut out_idx = 0;
        for (i, s) in recipe.slots.iter().enumerate() {
            match s.role {
                SlotRole::Input => out.push(([gx0 + 18.0, gy0 + 4.0, 18.0, 18.0], i)),
                SlotRole::Output => {
                    out.push(([gx0 + 102.0 + (out_idx as f32) * 22.0, gy0 + 16.0, 18.0, 18.0], i));
                    out_idx += 1;
                }
                SlotRole::Catalyst => out.push(([gx0 + 18.0, gy0 + 36.0, 18.0, 18.0], i)),
            }
        }
    } else if recipe.category == RecipeCategory::Smithing {
        for (i, s) in recipe.slots.iter().enumerate() {
            match s.role {
                SlotRole::Output => out.push(([gx0 + 118.0, gy0 + 20.0, 18.0, 18.0], i)),
                _ => {
                    let col = s.x.clamp(0, 2) as f32;
                    out.push(([gx0 + 6.0 + col * 24.0, gy0 + 20.0, 18.0, 18.0], i));
                }
            }
        }
    } else if recipe.category == RecipeCategory::Fuel || recipe.category == RecipeCategory::Composting {
        let mut out_idx = 0;
        for (i, s) in recipe.slots.iter().enumerate() {
            match s.role {
                SlotRole::Input | SlotRole::Catalyst => {
                    out.push(([gx0 + 24.0, gy0 + 20.0, 18.0, 18.0], i));
                }
                SlotRole::Output => {
                    out.push(([gx0 + 104.0 + (out_idx as f32) * 22.0, gy0 + 20.0, 18.0, 18.0], i));
                    out_idx += 1;
                }
            }
        }
    } else if recipe.category == RecipeCategory::Stonecutting {
        let mut out_idx = 0;
        for (i, s) in recipe.slots.iter().enumerate() {
            match s.role {
                SlotRole::Output => {
                    out.push(([gx0 + 104.0 + (out_idx as f32) * 22.0, gy0 + 20.0, 18.0, 18.0], i));
                    out_idx += 1;
                }
                _ => out.push(([gx0 + 24.0, gy0 + 20.0, 18.0, 18.0], i)),
            }
        }
    } else {
        // CraftingTable 3x3 / ModMachine / Custom
        let mut out_idx = 0;
        for (i, s) in recipe.slots.iter().enumerate() {
            match s.role {
                SlotRole::Output => {
                    out.push(([gx0 + 114.0, gy0 + 20.0 + (out_idx as f32) * 20.0, 18.0, 18.0], i));
                    out_idx += 1;
                }
                SlotRole::Input | SlotRole::Catalyst => {
                    let col = s.x.clamp(0, 2) as f32;
                    let row = s.y.clamp(0, 2) as f32;
                    out.push(([gx0 + col * 20.0, gy0 + row * 20.0, 18.0, 18.0], i));
                }
            }
        }
    }
    out
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn blocks(&self, _: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        let mut block = mod_api::Block::new("recipe_index", "minecraft:lectern");
        block.properties.hardness = Some(1.0);
        block.properties.render_shape = Some(RenderShape::Model);
        block.properties.occludes = Some(false);
        event.blocks.push(block);
    }

    fn items(&self, _: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        event
            .items
            .push(mod_api::Item::new("recipe_book", "minecraft:book"));
    }

    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let kind = registrar
            .block_entity_type("index")
            .blocks(&["recipe_index"])
            .build();
        registrar
            .block_entity_part(&kind, IndexBlock)
            .expect("block entity do recipe_index");
    }

    fn tags_updated(&self, host: mod_api::HostSide<'_>, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let mod_api::HostSide::Server(server) = host else {
            return;
        };
        let built = build_server_state(server);
        *SERVER_STATE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(built);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !is_jei_screen(event.screen) {
            return;
        }
        let gui_size = event.draw.size();
        let exclusions = host.screen_exclusion();
        let mouse = event.screen.mouse;

        with_client_ui(host, |ui| {
            ui.last_gui_size = gui_size;
            if !ui.config.overlay_enabled {
                return;
            }

            let mut hovered_tooltip: Option<Vec<Text>> = None;

            // --- Painel Esquerdo de Bookmarks ---
            if ui.config.show_bookmarks && !ui.config.bookmarks.is_empty() {
                if let Some(bm) = compute_bookmarks(event.screen, gui_size, &exclusions) {
                    event.draw.fill([bm.x, bm.y, bm.w, bm.h], 0xB8141418);
                    event.draw.fill([bm.x, bm.y, bm.w, 1.0], 0xFF4A4A58);
                    event
                        .draw
                        .fill([bm.x, bm.y + bm.h - 1.0, bm.w, 1.0], 0xFF4A4A58);

                    let per_page = (bm.cols * bm.rows).max(1);
                    let total_pages = ui.config.bookmarks.len().div_ceil(per_page).max(1);
                    let page = ui.bookmark_page.min(total_pages - 1);
                    let start = page * per_page;

                    if total_pages > 1 {
                        event.draw.fill(
                            bm.prev_btn,
                            if point_in(bm.prev_btn, mouse) { 0xFF5A5A70 } else { 0xFF343442 },
                        );
                        event.draw.text("<", [bm.prev_btn[0] + 4.0, bm.prev_btn[1] + 3.0], 0xFFFFFFFF, true);
                        event.draw.fill(
                            bm.next_btn,
                            if point_in(bm.next_btn, mouse) { 0xFF5A5A70 } else { 0xFF343442 },
                        );
                        event.draw.text(">", [bm.next_btn[0] + 4.0, bm.next_btn[1] + 3.0], 0xFFFFFFFF, true);
                    }
                    let title = "★";
                    let tw = event.draw.text_width(title);
                    event.draw.text(
                        title,
                        [bm.x + (bm.w - tw) * 0.5, bm.y + 6.0],
                        0xFFFFD54F,
                        true,
                    );

                    for idx in 0..per_page {
                        let Some(id) = ui.config.bookmarks.get(start + idx) else {
                            break;
                        };
                        let col = idx % bm.cols;
                        let row = idx / bm.cols;
                        let bx = bm.grid_x + (col as f32) * SLOT;
                        let by = bm.grid_y + (row as f32) * SLOT;
                        if ui.popup.is_none() && !ui.config_open && point_in([bx, by, SLOT, SLOT], mouse) {
                            event.draw.fill([bx, by, SLOT, SLOT], 0x55FFD54F);
                            let name = ui
                                .names_by_id
                                .get(id)
                                .cloned()
                                .unwrap_or_else(|| pretty_item_name(&ResourceLocation::parse(id).path));
                            hovered_tooltip = Some(item_tooltip_lines(ui, id, &name));
                        }
                        if let Some(k) = ui.by_id.get(id) {
                            let _ = event.draw.item(*k, [bx + 1.0, by + 1.0], 16.0);
                        }
                    }
                }
            }

            // --- Painel Direito Principal ---
            if let Some(panel) = compute_panel(event.screen, gui_size, &exclusions) {
                let items = filtered_items(ui);
                let per_page = (panel.cols * panel.rows).max(1);
                let total_pages = items.len().div_ceil(per_page).max(1);
                let page = ui.page.min(total_pages - 1);
                let start = page * per_page;

                event
                    .draw
                    .fill([panel.x, panel.y, panel.w, panel.h], 0xB8141418);
                event
                    .draw
                    .fill([panel.x, panel.y, panel.w, 1.0], 0xFF4A4A58);
                event
                    .draw
                    .fill([panel.x, panel.y + panel.h - 1.0, panel.w, 1.0], 0xFF4A4A58);

                let prev_col = if point_in(panel.prev_btn, mouse) { 0xFF5A5A70 } else { 0xFF343442 };
                let next_col = if point_in(panel.next_btn, mouse) { 0xFF5A5A70 } else { 0xFF343442 };
                event.draw.fill(panel.prev_btn, prev_col);
                event.draw.text("<", [panel.prev_btn[0] + 4.0, panel.prev_btn[1] + 3.0], 0xFFFFFFFF, true);
                event.draw.fill(panel.next_btn, next_col);
                event.draw.text(">", [panel.next_btn[0] + 4.0, panel.next_btn[1] + 3.0], 0xFFFFFFFF, true);

                let page_text = format!("{}/{}", page + 1, total_pages);
                let tw = event.draw.text_width(&page_text);
                event.draw.text(
                    &page_text,
                    [panel.x + (panel.w - tw) * 0.5, panel.y + 6.0],
                    0xFFE0E0E8,
                    true,
                );

                // Grade de itens
                for idx in 0..per_page {
                    let Some(item) = items.get(start + idx) else {
                        break;
                    };
                    let col = idx % panel.cols;
                    let row = idx / panel.cols;
                    let sx = panel.grid_x + (col as f32) * SLOT;
                    let sy = panel.grid_y + (row as f32) * SLOT;

                    // Destaca itens ocultos no Edit Mode
                    if ui.config.edit_mode && ui.config.hidden_items.contains(&item.full_id) {
                        event.draw.fill([sx, sy, SLOT, SLOT], 0x66AA2222);
                    }
                    if ui.popup.is_none() && !ui.config_open && point_in([sx, sy, SLOT, SLOT], mouse) {
                        event.draw.fill([sx, sy, SLOT, SLOT], 0x55FFFFFF);
                        hovered_tooltip = Some(item_tooltip_lines(ui, &item.full_id, &item.display_name));
                    }
                    let _ = event.draw.item(item.key, [sx + 1.0, sy + 1.0], 16.0);
                }

                // Barra de busca no rodapé + limpar + engrenagem de config
                let border = if ui.search_focused {
                    0xFFFFD54F
                } else if ui.config.cheat_mode {
                    0xFFFF5555
                } else if ui.config.edit_mode {
                    0xFF55FF55
                } else {
                    0xFF5A5A6A
                };
                let sb = panel.search_box;
                event
                    .draw
                    .fill([sb[0] - 1.0, sb[1] - 1.0, sb[2] + 2.0, sb[3] + 2.0], border);
                event.draw.fill(sb, 0xFF0E0E12);
                let display_q = if ui.query.is_empty() && !ui.search_focused {
                    "Buscar...".to_string()
                } else if ui.search_focused {
                    format!("{}_", ui.query)
                } else {
                    ui.query.clone()
                };
                let q_color = if ui.query.is_empty() && !ui.search_focused {
                    0xFF888899
                } else {
                    0xFFFFFFFF
                };
                let _ = event.draw.push_clip(sb);
                event.draw.text(&display_q, [sb[0] + 3.0, sb[1] + 3.0], q_color, false);
                let _ = event.draw.pop_clip();

                // Botão [x] limpar busca
                let cl = panel.clear_btn;
                event.draw.fill(cl, if point_in(cl, mouse) { 0xFF703434 } else { 0xFF2E2E3A });
                event.draw.text("x", [cl[0] + 3.0, cl[1] + 3.0], 0xFFCCCCCC, false);

                // Botão engrenagem [⚙] Configurações
                let cfg = panel.config_btn;
                let cfg_bg = if ui.config.cheat_mode {
                    0xFF8E2B2B
                } else if point_in(cfg, mouse) || ui.config_open {
                    0xFF5A5A70
                } else {
                    0xFF343442
                };
                event.draw.fill(cfg, cfg_bg);
                event.draw.text("*", [cfg[0] + 4.0, cfg[1] + 3.0], 0xFFFFD54F, true);
                if ui.popup.is_none() && !ui.config_open && point_in(cfg, mouse) {
                    hovered_tooltip = Some(vec![
                        Text::literal("Configurações do JEI Lite"),
                        Text::literal("§7Ctrl+Clique: Alternar Cheat Mode"),
                    ]);
                }
            }

            // --- Popup de Receitas / Usos ---
            if let Some(popup) = &ui.popup {
                let pr = popup_rect(gui_size);
                event.draw.fill([pr[0] - 1.0, pr[1] - 1.0, pr[2] + 2.0, pr[3] + 2.0], 0xFF707088);
                event.draw.fill(pr, 0xF2181822);

                // Botão Voltar (histórico)
                if !ui.popup_history.is_empty() {
                    let bb = popup_back_btn(pr);
                    event.draw.fill(bb, if point_in(bb, mouse) { 0xFF5A5A70 } else { 0xFF343442 });
                    event.draw.text("<", [bb[0] + 4.0, bb[1] + 2.0], 0xFFFFFFFF, true);
                }

                let title_x = if ui.popup_history.is_empty() { pr[0] + 6.0 } else { pr[0] + 24.0 };
                event.draw.text(&popup.title, [title_x, pr[1] + 6.0], 0xFFFFE082, true);

                let close_btn = popup_close_btn(pr);
                event.draw.fill(close_btn, if point_in(close_btn, mouse) { 0xFFB03A3A } else { 0xFF8B2E2E });
                event.draw.text("x", [close_btn[0] + 3.0, close_btn[1] + 2.0], 0xFFFFFFFF, true);

                if popup.groups.is_empty() {
                    event.draw.text(
                        "Nenhuma receita encontrada.",
                        [pr[0] + 14.0, pr[1] + 54.0],
                        0xFFCCCCCC,
                        true,
                    );
                } else {
                    // Abas de categorias
                    let mut tab_x = pr[0] + 6.0;
                    for (ti, group) in popup.groups.iter().enumerate().take(MAX_VISIBLE_TABS) {
                        let label = format!("{}({})", group.category.short_label(), group.recipes.len());
                        let tw = event.draw.text_width(&label) + 6.0;
                        let tr = [tab_x, pr[1] + 20.0, tw, 13.0];
                        let active = ti == popup.tab_index;
                        let bg = if active {
                            0xFF4A6FA5
                        } else if point_in(tr, mouse) {
                            0xFF3E3E50
                        } else {
                            0xFF282834
                        };
                        event.draw.fill(tr, bg);
                        event.draw.text(&label, [tr[0] + 3.0, tr[1] + 3.0], if active { 0xFFFFFFFF } else { 0xFFBBBBCC }, false);
                        tab_x += tw + 2.0;
                    }

                    if let Some(group) = popup.current_group() {
                        let r_idx = popup.recipe_index.min(group.recipes.len() - 1);
                        let recipe = &group.recipes[r_idx];

                        // Linha de info da receita
                        let mod_tag = pretty_mod_name(&recipe.id.namespace);
                        event.draw.text(
                            &format!("{} ({}/{}) · {}", group.category.display_name(), r_idx + 1, group.recipes.len(), mod_tag),
                            [pr[0] + 6.0, pr[1] + 35.0],
                            0xFFAAAABB,
                            false,
                        );

                        // Grade visual de fundo para CraftingTable / ModMachine
                        let gx0 = pr[0] + 18.0;
                        let gy0 = pr[1] + 46.0;
                        if matches!(recipe.category, RecipeCategory::CraftingTable | RecipeCategory::ModMachine | RecipeCategory::Custom) {
                            for row in 0..3 {
                                for col in 0..3 {
                                    event.draw.fill([gx0 + (col as f32) * 20.0, gy0 + (row as f32) * 20.0, 18.0, 18.0], 0xFF24242E);
                                }
                            }
                            event.draw.text("->", [gx0 + 76.0, gy0 + 25.0], 0xFFFFFFFF, true);
                        } else if recipe.category.is_furnace_like() {
                            event.draw.text("🔥", [gx0 + 22.0, gy0 + 24.0], 0xFFFFAA33, false);
                            event.draw.text("->", [gx0 + 62.0, gy0 + 20.0], 0xFFFFFFFF, true);
                            if let Some(ct) = recipe.cooking_time {
                                event.draw.text(&format!("{:.1}s", ct as f32 / 20.0), [gx0 + 54.0, gy0 + 36.0], 0xFFBBBBCC, false);
                            }
                            if let Some(xp) = recipe.experience {
                                if xp > 0.0 {
                                    event.draw.text(&format!("{xp:.1} XP"), [gx0 + 54.0, gy0 + 48.0], 0xFF88FF88, false);
                                }
                            }
                        } else if recipe.category == RecipeCategory::Smithing {
                            event.draw.text("+", [gx0 + 46.0, gy0 + 25.0], 0xFFCCCCCC, true);
                            event.draw.text("->", [gx0 + 94.0, gy0 + 25.0], 0xFFFFFFFF, true);
                        } else {
                            event.draw.text("->", [gx0 + 64.0, gy0 + 25.0], 0xFFFFFFFF, true);
                        }

                        // Desenha slots ativos (com rotação de alternativas)
                        for (rect, slot_idx) in layout_recipe_slots(pr, recipe) {
                            let s = &recipe.slots[slot_idx];
                            let active_id = s.active_item(ui.cycle_tick as usize);
                            let hovered = point_in(rect, mouse);
                            let border = if hovered {
                                0xFFFFD54F
                            } else if s.role == SlotRole::Catalyst {
                                0xFF55AAFF
                            } else if s.role == SlotRole::Output {
                                0xFF88CC88
                            } else {
                                0xFF424252
                            };
                            draw_recipe_slot(event, &ui.by_id, rect, active_id, s.count, border);
                            if hovered {
                                let name = ui
                                    .names_by_id
                                    .get(active_id)
                                    .cloned()
                                    .unwrap_or_else(|| pretty_item_name(&ResourceLocation::parse(active_id).path));
                                let mut lines = item_tooltip_lines(ui, active_id, &name);
                                if s.alternatives.len() > 1 {
                                    lines.push(Text::literal(format!("§e{} alternativas (Shift pausa)", s.alternatives.len())));
                                }
                                hovered_tooltip = Some(lines);
                            }
                        }

                        // Nota extra (durabilidade, % compostagem, ticks combustível, tipo custom de mod)
                        if let Some(note) = &recipe.note {
                            event.draw.text(note, [pr[0] + 46.0, pr[1] + pr[3] - 18.0], 0xFFFFCC80, false);
                        }

                        // Botões < e > de paginação dentro da aba
                        if group.recipes.len() > 1 {
                            let pb = popup_prev_btn(pr);
                            let nb = popup_next_btn(pr);
                            event.draw.fill(pb, if point_in(pb, mouse) { 0xFF5A5A70 } else { 0xFF343442 });
                            event.draw.text("<", [pb[0] + 4.0, pb[1] + 3.0], 0xFFFFFFFF, true);
                            event.draw.fill(nb, if point_in(nb, mouse) { 0xFF5A5A70 } else { 0xFF343442 });
                            event.draw.text(">", [nb[0] + 4.0, nb[1] + 3.0], 0xFFFFFFFF, true);
                        }

                        // Botão [+] Transferir para bancada / máquina de mod
                        if screen_has_crafting_or_menu(event.screen)
                            && !matches!(recipe.category, RecipeCategory::Fuel | RecipeCategory::Composting)
                        {
                            let tb = popup_transfer_btn(pr);
                            let tb_hover = point_in(tb, mouse);
                            event.draw.fill(tb, if tb_hover { 0xFF3FA34D } else { 0xFF2B7A37 });
                            event.draw.text("+", [tb[0] + 6.0, tb[1] + 4.0], 0xFFFFFFFF, true);
                            if tb_hover {
                                hovered_tooltip = Some(vec![
                                    Text::literal("Transferir itens para a grade / máquina"),
                                    Text::literal("§7Shift + clique: máximo possível"),
                                ]);
                            }
                        }
                    }
                }
            } else if ui.config_open {
                // --- Painel de Configuração Inline ---
                let cr = config_rect(gui_size);
                event.draw.fill([cr[0] - 1.0, cr[1] - 1.0, cr[2] + 2.0, cr[3] + 2.0], 0xFF707088);
                event.draw.fill(cr, 0xF2181822);
                event.draw.text("Configurações JEI Lite", [cr[0] + 8.0, cr[1] + 6.0], 0xFFFFE082, true);

                let rows = [
                    format!("Painel ativo: {}", if ui.config.overlay_enabled { "SIM" } else { "NÃO" }),
                    format!("Favoritos (A): {}", if ui.config.show_bookmarks { "SIM" } else { "NÃO" }),
                    format!("Cheat Mode: {}", if ui.config.cheat_mode { "LIGADO" } else { "DESL." }),
                    format!("Edit Mode (ocultar): {}", if ui.config.edit_mode { "LIGADO" } else { "DESL." }),
                    format!("Mod no tooltip: {}", if ui.config.show_mod_name { "SIM" } else { "NÃO" }),
                    format!("ID no tooltip: {}", if ui.config.show_item_id { "SIM" } else { "NÃO" }),
                    format!("Ordenação: {}", ui.config.sort_mode.label()),
                    format!("Restaurar ocultos ({})", ui.config.hidden_items.len()),
                ];
                for (i, label) in rows.iter().enumerate() {
                    let rr = config_row_rect(cr, i);
                    event.draw.fill(rr, if point_in(rr, mouse) { 0xFF3E4E6E } else { 0xFF282834 });
                    event.draw.text(label, [rr[0] + 4.0, rr[1] + 3.0], 0xFFFFFFFF, false);
                }
            }

            if let Some(lines) = hovered_tooltip {
                let _ = event.draw.gui_tooltip(&lines, mouse);
            }
        });
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !is_jei_screen(event.screen) {
            return Flow::Continue;
        }
        let mouse = event.screen.mouse;
        let exclusions = host.screen_exclusion();
        let ctrl = (event.modifiers & 2) != 0;
        let shift = (event.modifiers & 1) != 0;

        let mut save_needed = false;
        let flow = with_client_ui(host, |ui| {
            if !ui.config.overlay_enabled {
                return Flow::Continue;
            }

            // 1. Painel de configurações
            if ui.config_open {
                let cr = config_rect(ui.last_gui_size);
                if !point_in(cr, mouse) {
                    ui.config_open = false;
                    return Flow::Cancel;
                }
                for i in 0..8 {
                    if point_in(config_row_rect(cr, i), mouse) {
                        match i {
                            0 => ui.config.overlay_enabled = !ui.config.overlay_enabled,
                            1 => ui.config.show_bookmarks = !ui.config.show_bookmarks,
                            2 => ui.config.cheat_mode = !ui.config.cheat_mode,
                            3 => ui.config.edit_mode = !ui.config.edit_mode,
                            4 => ui.config.show_mod_name = !ui.config.show_mod_name,
                            5 => ui.config.show_item_id = !ui.config.show_item_id,
                            6 => {
                                ui.config.sort_mode = ui.config.sort_mode.next();
                                ui.page = 0;
                            }
                            7 => {
                                ui.config.restore_hidden();
                                ui.page = 0;
                            }
                            _ => {}
                        }
                        save_needed = true;
                        return Flow::Cancel;
                    }
                }
                return Flow::Cancel;
            }

            // 2. Popup de receitas / usos
            if let Some(popup_snapshot) = ui.popup.clone() {
                let pr = popup_rect(ui.last_gui_size);
                if !ui.popup_history.is_empty() && point_in(popup_back_btn(pr), mouse) {
                    ui.popup = ui.popup_history.pop();
                    return Flow::Cancel;
                }
                if point_in(popup_close_btn(pr), mouse) || !point_in(pr, mouse) {
                    ui.popup = None;
                    ui.popup_history.clear();
                    return Flow::Cancel;
                }

                // Abas de categoria
                let mut tab_x = pr[0] + 6.0;
                for (ti, group) in popup_snapshot.groups.iter().enumerate().take(MAX_VISIBLE_TABS) {
                    let label = format!("{}({})", group.category.short_label(), group.recipes.len());
                    let tw = (label.len() as f32) * 5.6 + 8.0;
                    let tr = [tab_x, pr[1] + 20.0, tw, 13.0];
                    if point_in(tr, mouse) {
                        if let Some(p) = &mut ui.popup {
                            p.tab_index = ti;
                            p.recipe_index = 0;
                        }
                        return Flow::Cancel;
                    }
                    tab_x += tw + 2.0;
                }

                if let Some(group) = popup_snapshot.current_group() {
                    if let Some(recipe) = popup_snapshot.current_recipe() {
                        // Transferir [+]
                        if screen_has_crafting_or_menu(event.screen)
                            && !matches!(recipe.category, RecipeCategory::Fuel | RecipeCategory::Composting)
                            && point_in(popup_transfer_btn(pr), mouse)
                        {
                            ui.pending_transfer = Some((recipe.id.full_id(), shift));
                            ui.popup = None;
                            ui.popup_history.clear();
                            return Flow::Cancel;
                        }

                        // Clique em qualquer ingrediente ou saída dentro do popup (navegação em cadeia!)
                        for (rect, slot_idx) in layout_recipe_slots(pr, recipe) {
                            if point_in(rect, mouse) {
                                let target_id = recipe.slots[slot_idx]
                                    .active_item(ui.cycle_tick as usize)
                                    .to_string();
                                let uses = event.button == 1;
                                open_recipe_popup(ui, &target_id, uses, true);
                                return Flow::Cancel;
                            }
                        }
                    }

                    // Paginação dentro da aba
                    if group.recipes.len() > 1 {
                        if point_in(popup_prev_btn(pr), mouse) {
                            if let Some(p) = &mut ui.popup {
                                p.recipe_index =
                                    (p.recipe_index + group.recipes.len() - 1) % group.recipes.len();
                            }
                            return Flow::Cancel;
                        }
                        if point_in(popup_next_btn(pr), mouse) {
                            if let Some(p) = &mut ui.popup {
                                p.recipe_index = (p.recipe_index + 1) % group.recipes.len();
                            }
                            return Flow::Cancel;
                        }
                    }
                }
                return Flow::Cancel;
            }

            // 3. Painel de Bookmarks (esquerda)
            if ui.config.show_bookmarks && !ui.config.bookmarks.is_empty() {
                if let Some(bm) = compute_bookmarks(event.screen, ui.last_gui_size, &exclusions) {
                    let per_page = (bm.cols * bm.rows).max(1);
                    let total_pages = ui.config.bookmarks.len().div_ceil(per_page).max(1);
                    if total_pages > 1 {
                        if point_in(bm.prev_btn, mouse) {
                            ui.bookmark_page = if ui.bookmark_page == 0 { total_pages - 1 } else { ui.bookmark_page - 1 };
                            return Flow::Cancel;
                        }
                        if point_in(bm.next_btn, mouse) {
                            ui.bookmark_page = (ui.bookmark_page + 1) % total_pages;
                            return Flow::Cancel;
                        }
                    }
                    if let Some(id) = hovered_bookmark_id(ui, &bm, mouse) {
                        if ui.config.cheat_mode && event.button == 0 {
                            if let Some(&key) = ui.by_id.get(&id) {
                                ui.pending_give = Some((key, if shift { 64 } else { 1 }));
                            }
                        } else {
                            open_recipe_popup(ui, &id, event.button == 1, true);
                        }
                        return Flow::Cancel;
                    }
                }
            }

            // 4. Painel principal (direita)
            let Some(panel) = compute_panel(event.screen, ui.last_gui_size, &exclusions) else {
                return Flow::Continue;
            };

            if point_in(panel.config_btn, mouse) {
                if ctrl {
                    ui.config.cheat_mode = !ui.config.cheat_mode;
                    save_needed = true;
                } else {
                    ui.config_open = !ui.config_open;
                }
                return Flow::Cancel;
            }
            if point_in(panel.clear_btn, mouse) {
                ui.query.clear();
                ui.page = 0;
                return Flow::Cancel;
            }
            if point_in(panel.search_box, mouse) {
                ui.search_focused = true;
                if event.button == 1 {
                    ui.query.clear();
                    ui.page = 0;
                }
                return Flow::Cancel;
            }
            ui.search_focused = false;

            if point_in(panel.prev_btn, mouse) {
                let items = filtered_items(ui);
                let total = items.len().div_ceil((panel.cols * panel.rows).max(1)).max(1);
                ui.page = if ui.page == 0 { total - 1 } else { ui.page - 1 };
                return Flow::Cancel;
            }
            if point_in(panel.next_btn, mouse) {
                let items = filtered_items(ui);
                let total = items.len().div_ceil((panel.cols * panel.rows).max(1)).max(1);
                ui.page = (ui.page + 1) % total;
                return Flow::Cancel;
            }

            if let Some((item_id, item_key)) =
                hovered_jei_item(ui, &panel, mouse).map(|i| (i.full_id.clone(), i.key))
            {
                if ui.config.edit_mode || ctrl {
                    ui.config.toggle_hidden(&item_id);
                    save_needed = true;
                    return Flow::Cancel;
                }
                if ui.config.cheat_mode && event.button == 0 {
                    ui.pending_give = Some((item_key, if shift { 64 } else { 1 }));
                    return Flow::Cancel;
                }
                let uses = event.button == 1;
                open_recipe_popup(ui, &item_id, uses, true);
                return Flow::Cancel;
            }

            Flow::Continue
        });

        if save_needed {
            with_client_ui(host, |ui| save_config(host, &ui.config));
        }
        flow
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if !is_jei_screen(event.screen) {
            return Flow::Continue;
        }
        let mouse = event.screen.mouse;
        let exclusions = host.screen_exclusion();
        with_client_ui(host, |ui| {
            if !ui.config.overlay_enabled {
                return Flow::Continue;
            }
            if let Some(panel) = compute_panel(event.screen, ui.last_gui_size, &exclusions) {
                if point_in([panel.x, panel.y, panel.w, panel.h], mouse) {
                    let items = filtered_items(ui);
                    let total = items.len().div_ceil((panel.cols * panel.rows).max(1)).max(1);
                    if event.scroll[1] < 0.0 {
                        ui.page = (ui.page + 1) % total;
                    } else if event.scroll[1] > 0.0 {
                        ui.page = if ui.page == 0 { total - 1 } else { ui.page - 1 };
                    }
                    return Flow::Cancel;
                }
            }
            if ui.config.show_bookmarks && !ui.config.bookmarks.is_empty() {
                if let Some(bm) = compute_bookmarks(event.screen, ui.last_gui_size, &exclusions) {
                    if point_in([bm.x, bm.y, bm.w, bm.h], mouse) {
                        let total = ui.config.bookmarks.len().div_ceil((bm.cols * bm.rows).max(1)).max(1);
                        if event.scroll[1] < 0.0 {
                            ui.bookmark_page = (ui.bookmark_page + 1) % total;
                        } else if event.scroll[1] > 0.0 {
                            ui.bookmark_page = if ui.bookmark_page == 0 { total - 1 } else { ui.bookmark_page - 1 };
                        }
                        return Flow::Cancel;
                    }
                }
            }
            Flow::Continue
        })
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !is_jei_screen(event.screen) {
            return Flow::Continue;
        }
        let ctrl = (event.modifiers & 2) != 0;
        let alt = (event.modifiers & 4) != 0;
        let exclusions = host.screen_exclusion();
        let mut save_needed = false;

        let flow = with_client_ui(host, |ui| {
            // Ctrl + O: alterna visibilidade do overlay
            if ctrl && event.key == "key.keyboard.o" {
                ui.config.overlay_enabled = !ui.config.overlay_enabled;
                save_needed = true;
                return Flow::Cancel;
            }
            if !ui.config.overlay_enabled {
                return Flow::Continue;
            }

            // Ctrl + F: foca barra de busca
            if ctrl && event.key == "key.keyboard.f" {
                ui.search_focused = true;
                return Flow::Cancel;
            }

            if event.key == "key.keyboard.escape" {
                if ui.config_open {
                    ui.config_open = false;
                    return Flow::Cancel;
                }
                if ui.popup.is_some() {
                    ui.popup = None;
                    ui.popup_history.clear();
                    return Flow::Cancel;
                }
                if ui.search_focused {
                    ui.search_focused = false;
                    return Flow::Cancel;
                }
                return Flow::Continue;
            }

            if ui.search_focused {
                if alt && event.key == "key.keyboard.up" {
                    if let Some(prev) = ui.history.prev() {
                        ui.query = prev.to_string();
                        ui.page = 0;
                    }
                    return Flow::Cancel;
                }
                if alt && event.key == "key.keyboard.down" {
                    if let Some(next) = ui.history.next() {
                        ui.query = next.to_string();
                        ui.page = 0;
                    }
                    return Flow::Cancel;
                }
                if event.key == "key.keyboard.backspace" {
                    ui.query.pop();
                    ui.page = 0;
                    return Flow::Cancel;
                }
                if event.key == "key.keyboard.enter" {
                    let q = ui.query.clone();
                    ui.history.push(&q);
                    ui.search_focused = false;
                    return Flow::Cancel;
                }
                return Flow::Cancel;
            }

            // Backspace volta no histórico do popup de receitas
            if event.key == "key.keyboard.backspace" && ui.popup.is_some() {
                if let Some(prev) = ui.popup_history.pop() {
                    ui.popup = Some(prev);
                } else {
                    ui.popup = None;
                }
                return Flow::Cancel;
            }

            // PageUp / PageDown (painel ou abas do popup com Ctrl)
            if event.key == "key.keyboard.page.up" || event.key == "key.keyboard.page.down" {
                let down = event.key == "key.keyboard.page.down";
                if let Some(p) = &mut ui.popup {
                    if ctrl && p.groups.len() > 1 {
                        p.tab_index = if down {
                            (p.tab_index + 1) % p.groups.len()
                        } else {
                            (p.tab_index + p.groups.len() - 1) % p.groups.len()
                        };
                        p.recipe_index = 0;
                        return Flow::Cancel;
                    } else if let Some(g) = p.current_group() {
                        let len = g.recipes.len().max(1);
                        p.recipe_index = if down {
                            (p.recipe_index + 1) % len
                        } else {
                            (p.recipe_index + len - 1) % len
                        };
                        return Flow::Cancel;
                    }
                }
                if let Some(panel) = compute_panel(event.screen, ui.last_gui_size, &exclusions) {
                    let items = filtered_items(ui);
                    let total = items.len().div_ceil((panel.cols * panel.rows).max(1)).max(1);
                    ui.page = if down {
                        (ui.page + 1) % total
                    } else if ui.page == 0 {
                        total - 1
                    } else {
                        ui.page - 1
                    };
                    return Flow::Cancel;
                }
            }

            // Tecla A: favoritar / desfavoritar item sob o cursor
            if event.key == "key.keyboard.a" {
                let target_id = compute_panel(event.screen, ui.last_gui_size, &exclusions)
                    .and_then(|p| hovered_jei_item(ui, &p, event.screen.mouse))
                    .map(|i| i.full_id.clone())
                    .or_else(|| {
                        compute_bookmarks(event.screen, ui.last_gui_size, &exclusions)
                            .and_then(|bm| hovered_bookmark_id(ui, &bm, event.screen.mouse))
                    })
                    .or_else(|| host.screen_hovered_item().map(|k| k.id(host)));

                if let Some(id) = target_id {
                    ui.config.toggle_bookmark(&id);
                    save_needed = true;
                    return Flow::Cancel;
                }
            }

            // Teclas R / U: Receitas / Usos
            if event.key == "key.keyboard.r" || event.key == "key.keyboard.u" {
                let uses = event.key == "key.keyboard.u";
                let target_id = compute_panel(event.screen, ui.last_gui_size, &exclusions)
                    .and_then(|p| hovered_jei_item(ui, &p, event.screen.mouse))
                    .map(|i| i.full_id.clone())
                    .or_else(|| {
                        compute_bookmarks(event.screen, ui.last_gui_size, &exclusions)
                            .and_then(|bm| hovered_bookmark_id(ui, &bm, event.screen.mouse))
                    })
                    .or_else(|| host.screen_hovered_item().map(|k| k.id(host)));

                if let Some(id) = target_id {
                    open_recipe_popup(ui, &id, uses, true);
                    return Flow::Cancel;
                }
            }

            Flow::Continue
        });

        if save_needed {
            with_client_ui(host, |ui| save_config(host, &ui.config));
        }
        flow
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if !is_jei_screen(event.screen) {
            return Flow::Continue;
        }
        with_client_ui(host, |ui| {
            if !ui.search_focused {
                return Flow::Continue;
            }
            if !event.c.is_control() && ui.query.len() < 64 {
                ui.query.push(event.c);
                ui.page = 0;
            }
            Flow::Cancel
        })
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let (pending_transfer, pending_give) = {
            let mut guard = CLIENT_UI
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(ui) = guard.as_mut() {
                ui.ticks_accum = ui.ticks_accum.wrapping_add(1);
                if ui.ticks_accum % 20 == 0 {
                    ui.cycle_tick = ui.cycle_tick.wrapping_add(1);
                }
                (ui.pending_transfer.take(), ui.pending_give.take())
            } else {
                (None, None)
            }
        };
        if let Some((recipe_id, max)) = pending_transfer {
            host.transfer_recipe_id(&recipe_id, max);
        }
        if let Some((item_key, count)) = pending_give {
            let _ = host.give(item_key, count);
        }
    }

    fn register_commands(
        &self,
        _: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("jei status"));
        event.commands.push(Command::new("jei mods"));
        event.commands.push(Command::new("jei search <query:text>"));
        event.commands.push(Command::new("jei recipe <item:word>"));
        event.commands.push(Command::new("jei uses <item:word>"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let path = event.command.literals.as_slice();
        if path.first().map(String::as_str) != Some("jei") {
            return Flow::Continue;
        }
        let sub = path.get(1).map(String::as_str).unwrap_or("");

        match sub {
            "status" => {
                let (recipes, items, types) = with_server_state(host, |s| {
                    (s.registry.len(), s.search.len(), s.recipe_types.len())
                });
                let _ = host.commands().feedback(Text::literal(format!(
                    "JEI Lite 0.2.0: {recipes} receitas, {items} ingredientes, {types} tipos de receita."
                )));
                Flow::Cancel
            }
            "mods" => {
                let lines: Vec<String> = with_server_state(host, |s| {
                    s.registry
                        .counts_by_mod()
                        .iter()
                        .map(|(ns, count)| format!("{} ({ns}): {count} receitas", pretty_mod_name(ns)))
                        .collect()
                });
                if lines.is_empty() {
                    let _ = host.commands().feedback(Text::literal("JEI: nenhum mod indexado."));
                } else {
                    for line in lines {
                        let _ = host.commands().feedback(Text::literal(line));
                    }
                }
                Flow::Cancel
            }
            "search" => {
                let Some(CommandArgumentValue::String(query)) = event.command.argument("query")
                else {
                    return Flow::Continue;
                };
                let matches: Vec<String> = with_server_state(host, |s| {
                    s.search
                        .search(query)
                        .into_iter()
                        .take(12)
                        .map(|ing| format!("{} [{}] ({})", ing.display_name, ing.mod_name, ing.id))
                        .collect()
                });
                if matches.is_empty() {
                    let _ = host
                        .commands()
                        .feedback(Text::literal(format!("JEI: nenhum resultado para '{query}'.")));
                } else {
                    for line in matches {
                        let _ = host.commands().feedback(Text::literal(line));
                    }
                }
                Flow::Cancel
            }
            "recipe" => {
                let Some(CommandArgumentValue::String(item)) = event.command.argument("item")
                else {
                    return Flow::Continue;
                };
                let lines: Vec<String> = with_server_state(host, |s| {
                    s.registry
                        .recipes_for_output(item)
                        .into_iter()
                        .take(10)
                        .map(|r| {
                            let inputs: Vec<String> = r
                                .slots
                                .iter()
                                .filter(|slot| slot.role != SlotRole::Output)
                                .map(|slot| slot.item_id.clone())
                                .collect();
                            format!("[{}] {} <- {}", r.category.display_name(), r.id, inputs.join(", "))
                        })
                        .collect()
                });
                if lines.is_empty() {
                    let _ = host
                        .commands()
                        .feedback(Text::literal(format!("JEI (R): nenhuma receita para '{item}'.")));
                } else {
                    for line in lines {
                        let _ = host.commands().feedback(Text::literal(line));
                    }
                }
                Flow::Cancel
            }
            "uses" => {
                let Some(CommandArgumentValue::String(item)) = event.command.argument("item")
                else {
                    return Flow::Continue;
                };
                let lines: Vec<String> = with_server_state(host, |s| {
                    s.registry
                        .uses_of_input(item)
                        .into_iter()
                        .take(10)
                        .map(|r| {
                            let outputs: Vec<String> = r
                                .slots
                                .iter()
                                .filter(|slot| slot.role == SlotRole::Output)
                                .map(|slot| slot.item_id.clone())
                                .collect();
                            let tail = if outputs.is_empty() {
                                r.note.clone().unwrap_or_default()
                            } else {
                                outputs.join(", ")
                            };
                            format!("[{}] {} -> {tail}", r.category.display_name(), r.id)
                        })
                        .collect()
                });
                if lines.is_empty() {
                    let _ = host
                        .commands()
                        .feedback(Text::literal(format!("JEI (U): nenhum uso para '{item}'.")));
                } else {
                    for line in lines {
                        let _ = host.commands().feedback(Text::literal(line));
                    }
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for IndexBlock {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        update_index_block(host, event.click.pos)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        update_index_block(host, event.click.pos)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for IndexBlock {
    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = false;
    }

    fn block_entity_tick(
        &self,
        _: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

fn update_index_block(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, pos)?;
    let count = with_server_state(host, |s| s.registry.len());
    let mut data = Compound::new();
    data.insert("IndexedRecipes".into(), Tag::Int(count as i32));
    let _ = entity.merge_data(host, data);
    host.block_entity_sync(pos);
    Some(InteractionResult::Success)
}
