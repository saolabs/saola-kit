use std::collections::BTreeMap;

use serde::Serialize;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum I18nError {
    #[error("Language tree exceeds 32 levels.")]
    MaxDepthExceeded,
    #[error("Invalid language key segment: {0}")]
    InvalidSegment(String),
    #[error("Language key exceeds 512 bytes: {0}")]
    KeyTooLong(String),
    #[error("Conflicting language path: {0}")]
    ConflictingPath(String),
    #[error("Language JSON exceeds the byte limit.")]
    JsonTooLarge,
    #[error("Language JSON exceeds the key limit.")]
    TooManyKeys,
    #[error("Duplicate language JSON key: {0}")]
    DuplicateJsonKey(String),
    #[error("Invalid language JSON: {0}")]
    InvalidJson(String),
    #[error("Unknown language scope: {0}")]
    UnknownScope(String),
    #[error("Language scope requires explicit key paths: {0}")]
    InvalidScopePath(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageNode {
    Leaf(String),
    Branch(BTreeMap<String, LanguageNode>),
}

impl LanguageNode {
    pub fn leaf(value: impl Into<String>) -> Self {
        Self::Leaf(value.into())
    }

    pub fn branch(children: BTreeMap<String, LanguageNode>) -> Self {
        Self::Branch(children)
    }

    pub fn as_leaf(&self) -> Option<&str> {
        match self {
            Self::Leaf(s) => Some(s.as_str()),
            Self::Branch(_) => None,
        }
    }

    pub fn as_branch(&self) -> Option<&BTreeMap<String, LanguageNode>> {
        match self {
            Self::Leaf(_) => None,
            Self::Branch(map) => Some(map),
        }
    }
}

impl Serialize for LanguageNode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Leaf(s) => serializer.serialize_str(s),
            Self::Branch(map) => map.serialize(serializer),
        }
    }
}

/// Validates, flattens, nests, and queries hierarchical translation dictionaries.
pub struct LanguageTree;

impl LanguageTree {
    pub fn flatten(tree: &BTreeMap<String, LanguageNode>) -> Result<BTreeMap<String, String>, I18nError> {
        let mut flat = BTreeMap::new();
        flatten_into(tree, "", 0, &mut flat)?;
        Ok(flat)
    }

    pub fn nest(flat: &BTreeMap<String, String>) -> Result<BTreeMap<String, LanguageNode>, I18nError> {
        let mut root: BTreeMap<String, LanguageNode> = BTreeMap::new();
        for (key, value) in flat {
            let parts: Vec<&str> = key.split('.').collect();
            insert_nested(&mut root, &parts, value, key)?;
        }
        Self::flatten(&root)?;
        Ok(root)
    }

    pub fn get<'a>(tree: &'a BTreeMap<String, LanguageNode>, key: &str) -> Option<&'a str> {
        let mut parts = key.split('.');
        let first = parts.next()?;
        let mut current = tree.get(first)?;
        for part in parts {
            current = current.as_branch()?.get(part)?;
        }
        current.as_leaf()
    }
}

fn validate_segment(segment: &str) -> Result<(), I18nError> {
    if segment.is_empty()
        || segment.contains('.')
        || segment.chars().any(char::is_whitespace)
        || matches!(segment, "__proto__" | "constructor" | "prototype")
    {
        return Err(I18nError::InvalidSegment(segment.to_owned()));
    }
    Ok(())
}

fn flatten_into(
    tree: &BTreeMap<String, LanguageNode>,
    prefix: &str,
    depth: usize,
    out: &mut BTreeMap<String, String>,
) -> Result<(), I18nError> {
    if depth > 32 {
        return Err(I18nError::MaxDepthExceeded);
    }
    for (segment, node) in tree {
        validate_segment(segment)?;
        let key = if prefix.is_empty() {
            segment.clone()
        } else {
            format!("{prefix}.{segment}")
        };
        if key.len() > 512 {
            return Err(I18nError::KeyTooLong(key));
        }
        match node {
            LanguageNode::Leaf(value) => {
                out.insert(key, value.clone());
            }
            LanguageNode::Branch(children) => {
                flatten_into(children, &key, depth + 1, out)?;
            }
        }
    }
    Ok(())
}

fn insert_nested(
    node: &mut BTreeMap<String, LanguageNode>,
    parts: &[&str],
    value: &str,
    full_key: &str,
) -> Result<(), I18nError> {
    let Some((&head, tail)) = parts.split_first() else {
        return Ok(());
    };
    validate_segment(head)?;

    if tail.is_empty() {
        if node.contains_key(head) {
            return Err(I18nError::ConflictingPath(full_key.to_owned()));
        }
        node.insert(head.to_owned(), LanguageNode::Leaf(value.to_owned()));
        return Ok(());
    }

    let entry = node
        .entry(head.to_owned())
        .or_insert_with(|| LanguageNode::Branch(BTreeMap::new()));

    match entry {
        LanguageNode::Branch(children) => insert_nested(children, tail, value, full_key),
        LanguageNode::Leaf(_) => Err(I18nError::ConflictingPath(full_key.to_owned())),
    }
}
