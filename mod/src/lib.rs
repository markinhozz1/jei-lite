//! Camada WASM do JEI Lite para o Horizon `f1bb66f`.
//!
//! - Lado cliente: desenha o painel lateral do JEI no inventário/criativo/baús
//!   (`screen_render_post`), com grid paginado de todos os itens registrados,
//!   barra de busca multi-token (`@mod`, `-exclusão`), scroll do mouse, tooltip
//!   vanilla e popup de receitas (`R` / clique esquerdo) e usos (`U` / clique direito).
//! - Lado servidor: indexa receitas vanilla em `tags_updated` (`ServerDataLoad`)
//!   e mantém os comandos `/jei status|search|recipe|uses`.

use jei_lite_core::{Ingredient, Recipe, RecipeRegistry, ResourceLocation, SearchEngine, SlotRole};
use mod_api::{
    BlockEntityPart, BlockEntityTickReply, BlockPart, BlocksEvent, ClientHost, ClientTickPostEvent,
    Command, CommandArgumentValue, Compound, Flow, Hooks, InteractionResult, ItemKey, ItemsEvent,
    RegisterCommandsEvent, Registrar, RegistrationContext, RenderShape, RunModCommandEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, ScreenView, ServerHost, Tag,
    TagsUpdateCause, TagsUpdatedEvent, Text, UseItemOnEvent, UseWithoutItemEvent,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

#[derive(Default)]
struct Mod;

struct IndexBlock;

#[derive(Default)]
struct JeiServerState {
    registry: RecipeRegistry,
    search: SearchEngine,
}

#[derive(Clone, Debug)]
struct ClientItem {
    key: ItemKey,
    full_id: String,
    display_name: String,
}

#[derive(Clone, Debug)]
struct RecipePopup {
    title: String,
    recipes: Vec<Recipe>,
    index: usize,
}

#[derive(Default)]
struct JeiClientUi {
    items: Vec<ClientItem>,
    by_id: BTreeMap<String, ItemKey>,
    search_engine: SearchEngine,
    query: String,
    search_focused: bool,
    page: usize,
    popup: Option<RecipePopup>,
    pending_transfer: Option<(String, bool)>,
    last_gui_size: [f32; 2],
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

fn build_server_state(host: &dyn ServerHost) -> JeiServerState {
    let mut registry = RecipeRegistry::new();
    let mut seen_items = BTreeSet::new();

    for recipe_type in [
        "minecraft:crafting",
        "minecraft:smelting",
        "minecraft:blasting",
        "minecraft:smoking",
        "minecraft:stonecutting",
    ] {
        for recipe in host.recipes_of_type(recipe_type).iter() {
            let _ = registry.load_vanilla_json(&recipe.id, &recipe.json.to_string());
        }
    }

    let mut search = SearchEngine::new();
    for item_id in registry.indexed_item_ids() {
        if seen_items.insert(item_id.clone()) {
            let loc = ResourceLocation::parse(&item_id);
            let display = pretty_item_name(&loc.path);
            search.add_ingredient(Ingredient::new(loc, display));
        }
    }

    JeiServerState { registry, search }
}

fn with_client_ui<R>(host: &dyn ClientHost, f: impl FnOnce(&mut JeiClientUi) -> R) -> R {
    let mut guard = CLIENT_UI
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let ui = guard.get_or_insert_with(|| build_client_ui(host));
    if ui.items.is_empty() {
        *ui = build_client_ui(host);
    }
    f(ui)
}

fn build_client_ui(host: &dyn ClientHost) -> JeiClientUi {
    let mut items = Vec::new();
    let mut by_id = BTreeMap::new();
    let mut search_engine = SearchEngine::new();

    for key in host.item_keys() {
        let full_id = key.id(host);
        if full_id == "minecraft:air" || full_id.is_empty() {
            continue;
        }
        let loc = ResourceLocation::parse(&full_id);
        let display_name = pretty_item_name(&loc.path);
        by_id.insert(full_id.clone(), key);
        search_engine.add_ingredient(Ingredient::new(loc, display_name.clone()));
        items.push(ClientItem {
            key,
            full_id,
            display_name,
        });
    }

    JeiClientUi {
        items,
        by_id,
        search_engine,
        query: String::new(),
        search_focused: false,
        page: 0,
        popup: None,
        pending_transfer: None,
        last_gui_size: [480.0, 270.0],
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
        "minecraft:sand" => "minecraft:sand",
        _ => clean,
    };
    by_id.get(fallback).copied()
}

fn pretty_item_name(path: &str) -> String {
    path.split('_')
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
    matches!(screen.id, "inventory" | "creative")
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
}

const SLOT: f32 = 18.0;

fn compute_panel(screen: &ScreenView<'_>, gui_size: [f32; 2]) -> Option<PanelMetrics> {
    let [gw, gh] = gui_size;
    let [sx, _sy, sw, _sh] = screen.rect;
    let left_edge = (sx + sw + 8.0).max(gw * 0.5 + 90.0);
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
    let search_box = [x + 4.0, y + h - 18.0, w - 8.0, 14.0];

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
    })
}

fn point_in(rect: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= rect[0]
        && p[0] <= rect[0] + rect[2]
        && p[1] >= rect[1]
        && p[1] <= rect[1] + rect[3]
}

fn filtered_items(ui: &JeiClientUi) -> Vec<&ClientItem> {
    if ui.query.trim().is_empty() {
        return ui.items.iter().collect();
    }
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

fn open_recipe_popup(ui: &mut JeiClientUi, item_id: &str, uses: bool) {
    let recipes = {
        let guard = SERVER_STATE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match guard.as_ref() {
            Some(state) => {
                let list = if uses {
                    state.registry.uses_of_input(item_id)
                } else {
                    state.registry.recipes_for_output(item_id)
                };
                list.into_iter().cloned().collect::<Vec<_>>()
            }
            None => Vec::new(),
        }
    };
    let loc = ResourceLocation::parse(item_id);
    let label = if uses { "Usos" } else { "Receitas" };
    ui.popup = Some(RecipePopup {
        title: format!("{label}: {}", pretty_item_name(&loc.path)),
        recipes,
        index: 0,
    });
}

fn popup_rect(gui_size: [f32; 2]) -> [f32; 4] {
    let w = 196.0;
    let h = 116.0;
    [(gui_size[0] - w) * 0.5, (gui_size[1] - h) * 0.5, w, h]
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
        let Some(panel) = compute_panel(event.screen, gui_size) else {
            return;
        };
        let mouse = event.screen.mouse;

        with_client_ui(host, |ui| {
            ui.last_gui_size = gui_size;
            let items = filtered_items(ui);
            let per_page = (panel.cols * panel.rows).max(1);
            let total_pages = items.len().div_ceil(per_page).max(1);
            let page = ui.page.min(total_pages - 1);
            let start = page * per_page;

            // Fundo e borda do painel lateral do JEI
            event
                .draw
                .fill([panel.x, panel.y, panel.w, panel.h], 0xB8141418);
            event
                .draw
                .fill([panel.x, panel.y, panel.w, 1.0], 0xFF4A4A58);
            event
                .draw
                .fill([panel.x, panel.y + panel.h - 1.0, panel.w, 1.0], 0xFF4A4A58);

            // Botões < e > de paginação
            let prev_col = if point_in(panel.prev_btn, mouse) {
                0xFF5A5A70
            } else {
                0xFF343442
            };
            let next_col = if point_in(panel.next_btn, mouse) {
                0xFF5A5A70
            } else {
                0xFF343442
            };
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
            let mut hovered: Option<&ClientItem> = None;
            for idx in 0..per_page {
                let Some(item) = items.get(start + idx) else {
                    break;
                };
                let col = idx % panel.cols;
                let row = idx / panel.cols;
                let sx = panel.grid_x + (col as f32) * SLOT;
                let sy = panel.grid_y + (row as f32) * SLOT;
                if ui.popup.is_none() && point_in([sx, sy, SLOT, SLOT], mouse) {
                    event.draw.fill([sx, sy, SLOT, SLOT], 0x55FFFFFF);
                    hovered = Some(*item);
                }
                let _ = event.draw.item(item.key, [sx + 1.0, sy + 1.0], 16.0);
            }

            // Barra de busca no rodapé
            let border = if ui.search_focused {
                0xFFFFD54F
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
            event
                .draw
                .text(&display_q, [sb[0] + 4.0, sb[1] + 3.0], q_color, false);

            // Popup de Receitas / Usos (se aberto)
            if let Some(popup) = &ui.popup {
                let pr = popup_rect(gui_size);
                event.draw.fill([pr[0] - 1.0, pr[1] - 1.0, pr[2] + 2.0, pr[3] + 2.0], 0xFF707088);
                event.draw.fill(pr, 0xF0181820);
                event
                    .draw
                    .text(&popup.title, [pr[0] + 6.0, pr[1] + 6.0], 0xFFFFE082, true);
                // Botão fechar [X]
                let close_btn = [pr[0] + pr[2] - 16.0, pr[1] + 4.0, 12.0, 12.0];
                event.draw.fill(close_btn, 0xFF8B2E2E);
                event
                    .draw
                    .text("x", [close_btn[0] + 3.0, close_btn[1] + 2.0], 0xFFFFFFFF, true);

                if popup.recipes.is_empty() {
                    event.draw.text(
                        "Nenhuma receita encontrada.",
                        [pr[0] + 10.0, pr[1] + 42.0],
                        0xFFCCCCCC,
                        true,
                    );
                } else {
                    let idx = popup.index.min(popup.recipes.len() - 1);
                    let recipe = &popup.recipes[idx];
                    let cat = format!("{:?} ({}/{})", recipe.category, idx + 1, popup.recipes.len());
                    event
                        .draw
                        .text(&cat, [pr[0] + 6.0, pr[1] + 20.0], 0xFFAAAABB, false);

                    // Desenha os 9 slots 3x3 da bancada de trabalho
                    for row in 0..3 {
                        for col in 0..3 {
                            let gx = pr[0] + 12.0 + (col as f32) * 20.0;
                            let gy = pr[1] + 34.0 + (row as f32) * 20.0;
                            event.draw.fill([gx, gy, 18.0, 18.0], 0xFF2B2B36);
                        }
                    }
                    // Preenche as entradas nas posições exatas (col, row)
                    for slot in &recipe.slots {
                        if slot.role != SlotRole::Input {
                            continue;
                        }
                        let col = slot.x.clamp(0, 2) as f32;
                        let row = slot.y.clamp(0, 2) as f32;
                        let gx = pr[0] + 12.0 + col * 20.0;
                        let gy = pr[1] + 34.0 + row * 20.0;
                        if let Some(k) = resolve_preview_key(&ui.by_id, &slot.item_id) {
                            let _ = event.draw.item(k, [gx + 1.0, gy + 1.0], 16.0);
                        }
                    }

                    // Seta ->
                    event
                        .draw
                        .text("->", [pr[0] + 84.0, pr[1] + 58.0], 0xFFFFFFFF, true);

                    // Saída
                    if let Some(out) = recipe.slots.iter().find(|s| s.role == SlotRole::Output) {
                        let ox = pr[0] + 112.0;
                        let oy = pr[1] + 52.0;
                        event.draw.fill([ox, oy, 22.0, 22.0], 0xFF3A3A4A);
                        if let Some(k) = resolve_preview_key(&ui.by_id, &out.item_id) {
                            let _ = event.draw.item(k, [ox + 3.0, oy + 3.0], 16.0);
                        }
                        if out.count > 1 {
                            event.draw.text(
                                &out.count.to_string(),
                                [ox + 14.0, oy + 13.0],
                                0xFFFFFFFF,
                                true,
                            );
                        }
                    }

                    // Botões < e > de paginação de receitas
                    if popup.recipes.len() > 1 {
                        let pb = popup_prev_btn(pr);
                        let nb = popup_next_btn(pr);
                        event.draw.fill(
                            pb,
                            if point_in(pb, mouse) { 0xFF5A5A70 } else { 0xFF343442 },
                        );
                        event.draw.text("<", [pb[0] + 4.0, pb[1] + 3.0], 0xFFFFFFFF, true);
                        event.draw.fill(
                            nb,
                            if point_in(nb, mouse) { 0xFF5A5A70 } else { 0xFF343442 },
                        );
                        event.draw.text(">", [nb[0] + 4.0, nb[1] + 3.0], 0xFFFFFFFF, true);
                    }

                    // Botão [+] Transferir itens para a Crafting Table / grade
                    let tb = popup_transfer_btn(pr);
                    let tb_hover = point_in(tb, mouse);
                    event
                        .draw
                        .fill(tb, if tb_hover { 0xFF3FA34D } else { 0xFF2B7A37 });
                    event
                        .draw
                        .text("+", [tb[0] + 6.0, tb[1] + 4.0], 0xFFFFFFFF, true);
                    if tb_hover {
                        let lines = [
                            Text::literal("Transferir itens para a grade"),
                            Text::literal("Shift + clique: máximo possível"),
                        ];
                        let _ = event.draw.gui_tooltip(&lines, mouse);
                    }
                }
            } else if let Some(item) = hovered {
                let lines = [
                    Text::literal(item.display_name.clone()),
                    Text::literal(item.full_id.clone()),
                    Text::literal("Esq/R: Receitas | Dir/U: Usos"),
                ];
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
        with_client_ui(host, |ui| {
            // Se o popup de receitas estiver aberto, trata clique nele primeiro
            if let Some(popup) = &mut ui.popup {
                let pr = popup_rect(ui.last_gui_size);
                let close_btn = [pr[0] + pr[2] - 16.0, pr[1] + 4.0, 12.0, 12.0];
                if point_in(close_btn, mouse) || !point_in(pr, mouse) {
                    ui.popup = None;
                    return Flow::Cancel;
                }
                if !popup.recipes.is_empty() {
                    let tb = popup_transfer_btn(pr);
                    if point_in(tb, mouse) {
                        let idx = popup.index.min(popup.recipes.len() - 1);
                        let recipe_id = popup.recipes[idx].id.full_id();
                        let max = (event.modifiers & 1) != 0;
                        ui.pending_transfer = Some((recipe_id, max));
                        ui.popup = None;
                        return Flow::Cancel;
                    }
                    if popup.recipes.len() > 1 {
                        if point_in(popup_prev_btn(pr), mouse) {
                            popup.index =
                                (popup.index + popup.recipes.len() - 1) % popup.recipes.len();
                            return Flow::Cancel;
                        }
                        if point_in(popup_next_btn(pr), mouse) {
                            popup.index = (popup.index + 1) % popup.recipes.len();
                            return Flow::Cancel;
                        }
                    }
                }
                return Flow::Cancel;
            }

            let Some(panel) = compute_panel(event.screen, ui.last_gui_size) else {
                return Flow::Continue;
            };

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

            if let Some(item_id) = hovered_jei_item(ui, &panel, mouse).map(|i| i.full_id.clone()) {
                let uses = event.button == 1;
                open_recipe_popup(ui, &item_id, uses);
                return Flow::Cancel;
            }

            Flow::Continue
        })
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
        with_client_ui(host, |ui| {
            let Some(panel) = compute_panel(event.screen, ui.last_gui_size) else {
                return Flow::Continue;
            };
            if !point_in([panel.x, panel.y, panel.w, panel.h], mouse) {
                return Flow::Continue;
            }
            let items = filtered_items(ui);
            let total = items.len().div_ceil((panel.cols * panel.rows).max(1)).max(1);
            if event.scroll[1] < 0.0 {
                ui.page = (ui.page + 1) % total;
            } else if event.scroll[1] > 0.0 {
                ui.page = if ui.page == 0 { total - 1 } else { ui.page - 1 };
            }
            Flow::Cancel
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
        with_client_ui(host, |ui| {
            if event.key == "key.keyboard.escape" {
                if ui.popup.is_some() {
                    ui.popup = None;
                    return Flow::Cancel;
                }
                if ui.search_focused {
                    ui.search_focused = false;
                    return Flow::Cancel;
                }
                return Flow::Continue;
            }

            if ui.search_focused {
                if event.key == "key.keyboard.backspace" {
                    ui.query.pop();
                    ui.page = 0;
                    return Flow::Cancel;
                }
                if event.key == "key.keyboard.enter" {
                    ui.search_focused = false;
                    return Flow::Cancel;
                }
                // Bloqueia a tecla 'E' de fechar o inventário enquanto digita na busca
                return Flow::Cancel;
            }

            if event.key == "key.keyboard.r" || event.key == "key.keyboard.u" {
                let uses = event.key == "key.keyboard.u";
                let panel = compute_panel(event.screen, ui.last_gui_size);
                let target_id = panel
                    .as_ref()
                    .and_then(|p| hovered_jei_item(ui, p, event.screen.mouse))
                    .map(|i| i.full_id.clone())
                    .or_else(|| host.screen_hovered_item().map(|k| k.id(host)));

                if let Some(id) = target_id {
                    open_recipe_popup(ui, &id, uses);
                    return Flow::Cancel;
                }
            }

            Flow::Continue
        })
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
            if !event.c.is_control() && ui.query.len() < 32 {
                ui.query.push(event.c);
                ui.page = 0;
            }
            Flow::Cancel
        })
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let pending = {
            let mut guard = CLIENT_UI
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.as_mut().and_then(|ui| ui.pending_transfer.take())
        };
        if let Some((recipe_id, max)) = pending {
            host.transfer_recipe_id(&recipe_id, max);
        }
    }

    fn register_commands(
        &self,
        _: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("jei status"));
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
                let (recipes, items) =
                    with_server_state(host, |s| (s.registry.len(), s.search.len()));
                let _ = host.commands().feedback(Text::literal(format!(
                    "JEI Lite: {recipes} receitas indexadas, {items} ingredientes na busca."
                )));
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
                        .take(10)
                        .map(|ing| format!("{} ({})", ing.display_name, ing.id))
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
                        .take(8)
                        .map(|r| {
                            let inputs: Vec<String> = r
                                .slots
                                .iter()
                                .filter(|slot| slot.role == SlotRole::Input)
                                .map(|slot| slot.item_id.clone())
                                .collect();
                            format!("[{:?}] {} <- {}", r.category, r.id, inputs.join(", "))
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
                        .take(8)
                        .map(|r| {
                            let outputs: Vec<String> = r
                                .slots
                                .iter()
                                .filter(|slot| slot.role == SlotRole::Output)
                                .map(|slot| slot.item_id.clone())
                                .collect();
                            format!("[{:?}] {} -> {}", r.category, r.id, outputs.join(", "))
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
