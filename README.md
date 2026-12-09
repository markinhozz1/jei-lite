# JEI Lite (Horizon)

Mod de índice de receitas (**R** / **U**) e busca multi-token em **Rust (WASM)** para o **Horizon**, desenvolvido com base no **JEI (Just Enough Items)**.

> [!IMPORTANT]
> **Compatibilidade obrigatória — Versão específica do Horizon**
>
> | Componente | Versão suportada |
> | :--- | :--- |
> | **Horizon** | **Nightly `2026-11-22` · commit `f1bb66f`** (`f1bb66f353cf67f2aa4665293fc75c8d91186fc7`) |
> | **Minecraft** | `26.3` |
> | **Horizon Mod API** | `0.2` (WASM) |
> | **Versão do Mod** | `0.1.0` (`jei_lite`) |
>
> **Aviso:** Este mod foi compilado e testado especificamente para o **Horizon Nightly `2026-11-22` (`f1bb66f`)**. Ele **não funciona em versões mais recentes do Horizon** devido a mudanças de ABI/SDK entre builds.

---

## Recursos

- **Painel lateral no inventário / criativo / baús**: grade paginada com todos os itens registrados.
- **Busca multi-token**: suporte a `@mod`, `#tag`, `$tooltip` e `-exclusão`.
- **Receitas e usos**:
  - **`R`** ou **clique esquerdo** no item — ver receitas (`crafting`, `smelting`, `blasting`, `smoking`, `stonecutting`).
  - **`U`** ou **clique direito** no item — ver usos do item em receitas.
  - Scroll do mouse para navegar nas páginas.
- **Comandos no jogo**: `/jei status`, `/jei search`, `/jei recipe`, `/jei uses`.

---

## Instalação rápida (`.hmod`)

1. Certifique-se de estar usando o **Horizon Nightly `2026-11-22` (`f1bb66f`)** (Minecraft `26.3`).
2. Baixe o arquivo `jei_lite.hmod` na aba **Releases** deste repositório.
3. Copie `jei_lite.hmod` para a pasta de mods do Horizon:
   - Windows: `%APPDATA%\horizon\horizon-mods\jei_lite.hmod`
4. Ative o mod no launcher do Horizon (ou adicione `mod.jei_lite:true` em `%APPDATA%\horizon\horizon-mods.txt`).

---

## Estrutura e Compilação

- `crates/jei-lite-core`: regras puras (`#![forbid(unsafe_code)]`) — motor de busca multi-token, índice invertido de receitas (`R`/`U`), parser de receitas JSON vanilla e layout de grade.
- `mod/`: camada WASM (`jei_lite`) para o Horizon `f1bb66f`.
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
