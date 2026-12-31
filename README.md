# JEI Lite (Horizon)

Mod de índice de receitas (**R** / **U** / **A**), favoritos (bookmarks), combustível, compostagem e busca multi-token em **Rust (WASM)** para o **Horizon**, desenvolvido com base no **JEI (Just Enough Items)**.

> [!IMPORTANT]
> **Compatibilidade obrigatória — Versão específica do Horizon**
>
> | Componente | Versão suportada |
> | :--- | :--- |
> | **Horizon** | **Nightly `2026-12-13` · commit `7ec3f5b`** (`7ec3f5b46c2cd06bff377e8080bffef3e7edff19`) |
> | **Minecraft** | `26.3` |
> | **Horizon Mod API** | `0.2` (WASM) |
> | **Versão do Mod** | `0.2.0` (`jei_lite`) |
>
> **Aviso:** Este mod foi compilado e testado especificamente para o **Horizon Nightly `2026-12-13` (`7ec3f5b`)**. Ele **não funciona em outras versões do Horizon** devido a mudanças de ABI/SDK entre builds.

---

## Recursos (`0.2.0`)

- **Painel lateral em qualquer container**: inventário, criativo, bancadas, fornos, baús e máquinas de mods, respeitando `host.screen_exclusion()`.
- **Favoritos (Bookmarks)**: barra lateral esquerda persistida em disco (`config.json`), alternada com a tecla **`A`**.
- **Descoberta dinâmica de receitas (`host.recipe_types()`)**:
  - Vanilla: `crafting`, `smelting`, `blasting`, `smoking`, `campfire_cooking`, `stonecutting`, `smithing_transform`, `smithing_trim`, `crafting_transmute`, `crafting_dye`.
  - Extra: **Combustível** (`item_burn_time`) e **Compostagem** (`item_compost_chance`).
  - Mods: suporte a receitas customizadas de mods (incluindo `agritechtwo:durability_shapeless` e máquinas de AE2, ExtendedAE, Voidworks, Farmer's Delight, Essence Crops, Apiaryworks, Cobblemon, Sophisticated Backpacks, etc.).
- **Busca multi-token estilo JEI original**:
  - `@mod` (com aliases de mods rebrandeados: `@enderio`, `@mystical`, `@productivebees`, `@pipez`…)
  - `#tag`, `$tooltip`, `&id`, `%tab`, `-exclusão`, `|` OR, `"frases entre aspas"`
  - Histórico de busca (`Alt+↑` / `Alt+↓`).
- **Popup rico de Receitas e Usos**:
  - Abas clicáveis por categoria (`Ctrl+PageUp` / `Ctrl+PageDown`), histórico de navegação (**`Backspace`** / `<`).
  - Layouts adaptados para Bancada, Fornalha/Fogueira (tempo e XP), Ferraria, Cortador, Combustível, Compostagem e Máquinas.
  - Rotação automática de ingredientes alternativos, clique em cadeia em qualquer ingrediente/saída e botão **`+`** (`Shift` para máximo).
- **Configuração inline (engrenagem)**: toggles de overlay (`Ctrl+O`), bookmarks, **Cheat Mode** (criativo, desligado por padrão), **Edit Mode / ocultar itens** (`Ctrl+Clique`), nome do mod no tooltip, IDs, ordenação (`Criativo`/`Nome`/`Mod`) e restauração de ocultos.
- **Comandos no jogo**: `/jei status`, `/jei mods`, `/jei search`, `/jei recipe`, `/jei uses`.

---

## Instalação rápida (`.hmod`)

1. Certifique-se de estar usando o **Horizon Nightly `2026-12-13` (`7ec3f5b`)** (Minecraft `26.3`).
2. Baixe o arquivo `jei_lite.hmod` na aba **Releases** deste repositório.
3. Copie `jei_lite.hmod` para a pasta de mods do Horizon:
   - Windows: `%APPDATA%\horizon\horizon-mods\jei_lite.hmod`
4. Ative o mod no launcher do Horizon (ou adicione `mod.jei_lite:true` em `%APPDATA%\horizon\horizon-mods.txt`).

---

## Estrutura e Compilação

- `crates/jei-lite-core`: regras puras (`#![forbid(unsafe_code)]`) — motor de busca multi-token, índice invertido de receitas (`R`/`U`), parser de receitas JSON vanilla/mods, configurações/favoritos e layout de grade.
- `mod/`: camada WASM (`jei_lite`) para o Horizon `7ec3f5b`.
- `crates/hmod-load`: validador offline do `.hmod` e checagem de `BlockPart`.

### Testes
```powershell
cargo test --workspace
cargo clippy --all-targets -- -D warnings
```

---

## Créditos e Inspiração

Este projeto foi desenvolvido com base no **JEI (Just Enough Items)**, reimplementado em Rust para rodar como mod WASM no Horizon. Todos os direitos do mod original pertencem aos autores do JEI.

---

## Licença

MIT
