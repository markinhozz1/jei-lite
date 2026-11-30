//! Identificadores e ingredientes indexáveis no JEI.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResourceLocation {
    pub namespace: String,
    pub path: String,
}

impl ResourceLocation {
    #[must_use]
    pub fn new(namespace: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            path: path.into(),
        }
    }

    #[must_use]
    pub fn parse(id: &str) -> Self {
        if let Some((ns, path)) = id.split_once(':') {
            Self::new(ns, path)
        } else {
            Self::new("minecraft", id)
        }
    }

    #[must_use]
    pub fn full_id(&self) -> String {
        format!("{}:{}", self.namespace, self.path)
    }
}

impl fmt::Display for ResourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: ResourceLocation,
    pub display_name: String,
    pub tags: Vec<String>,
    pub tooltips: Vec<String>,
}

impl Ingredient {
    #[must_use]
    pub fn new(id: ResourceLocation, display_name: impl Into<String>) -> Self {
        Self {
            id,
            display_name: display_name.into(),
            tags: Vec::new(),
            tooltips: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    #[must_use]
    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tooltips.push(tip.into());
        self
    }
}
