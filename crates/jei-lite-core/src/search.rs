//! Motor de busca multi-token estilo JEI original:
//! - `@mod` (namespace, nome amigável ou alias do mod)
//! - `#tag` / `$tooltip` (com suporte flexível a tags e tooltips)
//! - `&id` (ID completo `namespace:path`)
//! - `%tab` (aba do criativo)
//! - `-exclusão` (negação de qualquer token)
//! - `|` (OR entre grupos de busca)
//! - `"frases entre aspas"`
//! - Histórico de busca (`SearchHistory`)

use crate::ingredient::{mod_search_aliases, Ingredient};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchToken {
    Name(String),
    Mod(String),
    Tag(String),
    Tooltip(String),
    Id(String),
    CreativeTab(String),
    Exclude(Box<SearchToken>),
}

fn fold_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.to_lowercase().chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        };
        out.push(mapped);
    }
    out
}

fn fold_mod_id(input: &str) -> String {
    fold_text(input)
        .chars()
        .filter(|&c| c != '_' && c != '-' && c != ' ' && c != '(' && c != ')')
        .collect()
}

/// Divide a query respeitando aspas `"..."` e barra de escape `\`.
fn tokenize_terms(input: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars();

    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    terms.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        terms.push(current);
    }
    terms
}

impl SearchToken {
    /// Analisa um único ramo AND (sem `|`).
    #[must_use]
    pub fn parse_query(query: &str) -> Vec<Self> {
        tokenize_terms(query)
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(|part| Self::parse_one(&part))
            .collect()
    }

    /// Analisa a query completa com suporte a `|` (OR entre grupos AND).
    #[must_use]
    pub fn parse_query_or(query: &str) -> Vec<Vec<Self>> {
        let mut groups = Vec::new();
        for branch in query.split('|') {
            let tokens = Self::parse_query(branch);
            if !tokens.is_empty() {
                groups.push(tokens);
            }
        }
        groups
    }

    fn parse_one(raw: &str) -> Self {
        if let Some(rest) = raw.strip_prefix('-') {
            if !rest.is_empty() {
                return Self::Exclude(Box::new(Self::parse_one(rest)));
            }
        }
        let lower = fold_text(raw);
        if let Some(rest) = lower.strip_prefix('@') {
            Self::Mod(rest.to_string())
        } else if let Some(rest) = lower.strip_prefix('#') {
            Self::Tag(rest.to_string())
        } else if let Some(rest) = lower.strip_prefix('$') {
            Self::Tooltip(rest.to_string())
        } else if let Some(rest) = lower.strip_prefix('&') {
            Self::Id(rest.to_string())
        } else if let Some(rest) = lower.strip_prefix('%') {
            Self::CreativeTab(rest.to_string())
        } else {
            Self::Name(lower)
        }
    }

    #[must_use]
    pub fn matches(&self, ing: &Ingredient) -> bool {
        match self {
            Self::Name(q) => {
                if let Some((ns, path)) = q.split_once(':') {
                    let ns_ok = mod_matches(ing, ns);
                    let path_ok = path.is_empty()
                        || fold_text(&ing.id.path).contains(path)
                        || fold_text(&ing.display_name).contains(path);
                    ns_ok && path_ok
                } else {
                    fold_text(&ing.display_name).contains(q)
                        || fold_text(&ing.id.path).contains(q)
                }
            }
            Self::Mod(m) => {
                if m.is_empty() {
                    ing.id.namespace != "minecraft"
                } else {
                    mod_matches(ing, m)
                }
            }
            Self::Tag(t) => ing.tags.iter().any(|tag| fold_text(tag).contains(t)),
            Self::Tooltip(tip) => ing
                .tooltips
                .iter()
                .any(|line| fold_text(line).contains(tip)),
            Self::Id(id) => fold_text(&ing.id.full_id()).contains(id),
            Self::CreativeTab(tab) => ing
                .creative_tabs
                .iter()
                .any(|t| fold_text(t).contains(tab)),
            Self::Exclude(inner) => !inner.matches(ing),
        }
    }
}

fn mod_matches(ing: &Ingredient, query: &str) -> bool {
    let target = fold_mod_id(query);
    if target.is_empty() {
        return true;
    }
    if fold_mod_id(&ing.id.namespace).contains(&target) {
        return true;
    }
    if fold_mod_id(&ing.mod_name).contains(&target) {
        return true;
    }
    mod_search_aliases(&ing.id.namespace)
        .iter()
        .any(|alias| fold_mod_id(alias).contains(&target))
}

#[derive(Clone, Debug, Default)]
pub struct SearchEngine {
    ingredients: Vec<Ingredient>,
}

impl SearchEngine {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_ingredient(&mut self, ing: Ingredient) {
        self.ingredients.push(ing);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.ingredients.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ingredients.is_empty()
    }

    #[must_use]
    pub fn search(&self, query: &str) -> Vec<&Ingredient> {
        let groups = SearchToken::parse_query_or(query);
        if groups.is_empty() {
            return self.ingredients.iter().collect();
        }
        self.ingredients
            .iter()
            .filter(|ing| {
                groups
                    .iter()
                    .any(|group| group.iter().all(|tok| tok.matches(ing)))
            })
            .collect()
    }
}

/// Histórico de buscas navegável (Alt + ↑/↓ ou botões).
#[derive(Clone, Debug, Default)]
pub struct SearchHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
    max_entries: usize,
}

impl SearchHistory {
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            cursor: None,
            max_entries: max_entries.max(1),
        }
    }

    pub fn push(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.entries.last().map(String::as_str) == Some(trimmed) {
            self.cursor = None;
            return;
        }
        self.entries.push(trimmed.to_string());
        if self.entries.len() > self.max_entries {
            self.entries.remove(0);
        }
        self.cursor = None;
    }

    pub fn prev(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        let next_idx = match self.cursor {
            Some(0) => 0,
            Some(i) => i - 1,
            None => self.entries.len() - 1,
        };
        self.cursor = Some(next_idx);
        self.entries.get(next_idx).map(String::as_str)
    }

    pub fn next(&mut self) -> Option<&str> {
        let i = self.cursor?;
        if i + 1 < self.entries.len() {
            self.cursor = Some(i + 1);
            self.entries.get(i + 1).map(String::as_str)
        } else {
            self.cursor = None;
            Some("")
        }
    }
}
