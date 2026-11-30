//! Camada WASM do JEI Lite para o Horizon `f1bb66f`.
//!
//! As regras ficam em `jei-lite-core`. Aqui registramos o bloco
//! `jei_lite:recipe_index`, o item `jei_lite:recipe_book`, indexamos as
//! receitas reais do servidor em `tags_updated` (`ServerDataLoad`) e
//! expomos os comandos `/jei status`, `/jei search <query>`, `/jei recipe <item>`
//! e `/jei uses <item>`.

use jei_lite_core::{Ingredient, RecipeRegistry, ResourceLocation, SearchEngine, SlotRole};
use mod_api::{
    BlockEntityPart, BlockEntityTickReply, BlockPart, BlocksEvent, Command, CommandArgumentValue,
    Compound, Flow, Hooks, InteractionResult, ItemsEvent, RegisterCommandsEvent, Registrar,
    RegistrationContext, RenderShape, RunModCommandEvent, ServerHost, ServerTickEvent,
    ServerTickPhase, Tag, TagsUpdateCause, TagsUpdatedEvent, Text, UseItemOnEvent,
    UseWithoutItemEvent,
};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

#[derive(Default)]
struct Mod;

struct IndexBlock;

#[derive(Default)]
struct JeiState {
    registry: RecipeRegistry,
    search: SearchEngine,
}

static TICKS: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<Option<JeiState>> = Mutex::new(None);

fn with_state<R>(host: &dyn ServerHost, f: impl FnOnce(&mut JeiState) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|poison| poison.into_inner());
    let state = guard.get_or_insert_with(|| build_state(host));
    f(state)
}

fn build_state(host: &dyn ServerHost) -> JeiState {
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

    // Indexa todos os itens vistos nas receitas carregadas.
    let mut search = SearchEngine::new();
    for item_id in registry.indexed_item_ids() {
        if seen_items.insert(item_id.clone()) {
            let loc = ResourceLocation::parse(&item_id);
            let display = loc.path.replace('_', " ");
            search.add_ingredient(Ingredient::new(loc, display));
        }
    }

    JeiState { registry, search }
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
        let built = build_state(server);
        *STATE.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(built);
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
                let (recipes, items) = with_state(host, |s| (s.registry.len(), s.search.len()));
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
                let matches: Vec<String> = with_state(host, |s| {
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
                let lines: Vec<String> = with_state(host, |s| {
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
                let lines: Vec<String> = with_state(host, |s| {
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

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let ticks = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
        if ticks % 200 == 0 {
            let _ = host
                .messages()
                .broadcast(Text::literal(format!("jei_lite: {ticks} server ticks")));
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
    let count = with_state(host, |s| s.registry.len());
    let mut data = Compound::new();
    data.insert("IndexedRecipes".into(), Tag::Int(count as i32));
    let _ = entity.merge_data(host, data);
    host.block_entity_sync(pos);
    Some(InteractionResult::Success)
}
