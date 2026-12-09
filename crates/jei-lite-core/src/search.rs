//! Motor de busca multi-token estilo JEI (`@mod`, `#tag`, `$tooltip`, `-exclusão`).

use crate::ingredient::Ingredient;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchToken {
    Name(String),
    Mod(String),
    Tag(String),
    Tooltip(String),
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
        .filter(|&c| c != '_' && c != '-' && c != ' ')
        .collect()
}

impl SearchToken {
    #[must_use]
    pub fn parse_query(query: &str) -> Vec<Self> {
        query
            .split_whitespace()
            .filter(|part| !part.is_empty())
            .map(Self::parse_one)
            .collect()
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
        } else {
            Self::Name(lower)
        }
    }

    #[must_use]
    pub fn matches(&self, ing: &Ingredient) -> bool {
        match self {
            Self::Name(q) => {
                if let Some((ns, path)) = q.split_once(':') {
                    let ns_ok = fold_mod_id(&ing.id.namespace).contains(&fold_mod_id(ns));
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
                let target = fold_mod_id(m);
                if target.is_empty() {
                    ing.id.namespace != "minecraft"
                } else {
                    fold_mod_id(&ing.id.namespace).contains(&target)
                }
            }
            Self::Tag(t) => ing.tags.iter().any(|tag| fold_text(tag).contains(t)),
            Self::Tooltip(tip) => ing.tooltips.iter().any(|line| fold_text(line).contains(tip)),
            Self::Exclude(inner) => !inner.matches(ing),
        }
    }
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
        let tokens = SearchToken::parse_query(query);
        self.ingredients
            .iter()
            .filter(|ing| tokens.iter().all(|tok| tok.matches(ing)))
            .collect()
    }
}
