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
        let lower = raw.to_ascii_lowercase();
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
                ing.display_name.to_ascii_lowercase().contains(q)
                    || ing.id.path.to_ascii_lowercase().contains(q)
            }
            Self::Mod(m) => ing.id.namespace.to_ascii_lowercase().contains(m),
            Self::Tag(t) => ing
                .tags
                .iter()
                .any(|tag| tag.to_ascii_lowercase().contains(t)),
            Self::Tooltip(tip) => ing
                .tooltips
                .iter()
                .any(|line| line.to_ascii_lowercase().contains(tip)),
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
