# JEI Lite

Reimplementação limpa em Rust, no espírito do Just Enough Items (JEI), para o [Horizon](https://github.com/rdbtCVS/horizon) (commit `f1bb66f353cf67f2aa4665293fc75c8d91186fc7`).

## Estrutura

- `crates/jei-lite-core`: regras puras (`#![forbid(unsafe_code)]`), sem dependência do jogo — motor de busca multi-token (`@mod`, `#tag`, `$tooltip`, `-exclusão`), índice invertido de receitas (`R` por saída e `U` por entrada), parser de receitas JSON vanilla e cálculo de grade/exclusões de UI.
- `mod/`: camada WASM (`jei_lite`) para o Horizon, com registro de `jei_lite:recipe_index`, `jei_lite:recipe_book`, indexação de receitas do servidor em `tags_updated` e comandos `/jei status|search|recipe|uses`.
- `crates/hmod-load`: validador offline do `.hmod` e checagem de duplicação de `BlockPart`.

## Testes

```bash
cargo test --workspace
cargo clippy --all-targets -- -D warnings
```
