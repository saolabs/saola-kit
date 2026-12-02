use std::collections::BTreeMap;

use super::tree::{I18nError, LanguageNode, LanguageTree};

pub const DEFAULT_MAX_BYTES: usize = 2_097_152;
pub const DEFAULT_MAX_KEYS: usize = 10_000;

/// Strict JSON parser for language dictionaries: accepts only objects and string leaves,
/// rejecting duplicate keys before deserialization can overwrite them.
pub struct LanguageJson;

impl LanguageJson {
    pub fn decode_default(json: &str) -> Result<BTreeMap<String, LanguageNode>, I18nError> {
        Self::decode(json, DEFAULT_MAX_BYTES, DEFAULT_MAX_KEYS)
    }

    pub fn decode(
        json: &str,
        max_bytes: usize,
        max_keys: usize,
    ) -> Result<BTreeMap<String, LanguageNode>, I18nError> {
        if json.len() > max_bytes {
            return Err(I18nError::JsonTooLarge);
        }
        let mut parser = Parser {
            src: json,
            bytes: json.as_bytes(),
            offset: 0,
            keys: 0,
            max_keys,
        };
        let tree = parser.object(0)?;
        parser.skip_whitespace();
        if parser.offset != parser.bytes.len() {
            return Err(I18nError::InvalidJson(
                "Unexpected data after language JSON.".to_owned(),
            ));
        }
        LanguageTree::flatten(&tree)?;
        Ok(tree)
    }
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    offset: usize,
    keys: usize,
    max_keys: usize,
}

impl<'a> Parser<'a> {
    fn object(&mut self, depth: usize) -> Result<BTreeMap<String, LanguageNode>, I18nError> {
        if depth > 32 {
            return Err(I18nError::MaxDepthExceeded);
        }
        self.skip_whitespace();
        if self.peek() != Some(b'{') {
            return Err(I18nError::InvalidJson(
                "Language JSON must contain objects and string leaves only.".to_owned(),
            ));
        }
        self.offset += 1;

        let mut tree = BTreeMap::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.offset += 1;
            return Ok(tree);
        }

        loop {
            let key = self.string()?;
            if tree.contains_key(&key) {
                return Err(I18nError::DuplicateJsonKey(key));
            }
            self.keys += 1;
            if self.keys > self.max_keys {
                return Err(I18nError::TooManyKeys);
            }

            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(I18nError::InvalidJson("Missing JSON colon.".to_owned()));
            }
            self.offset += 1;

            self.skip_whitespace();
            let node = if self.peek() == Some(b'{') {
                LanguageNode::Branch(self.object(depth + 1)?)
            } else {
                LanguageNode::Leaf(self.string()?)
            };
            tree.insert(key, node);

            self.skip_whitespace();
            match self.peek() {
                Some(b'}') => {
                    self.offset += 1;
                    return Ok(tree);
                }
                Some(b',') => {
                    self.offset += 1;
                }
                _ => {
                    return Err(I18nError::InvalidJson(
                        "Missing JSON comma or closing brace.".to_owned(),
                    ));
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, I18nError> {
        self.skip_whitespace();
        let start = self.offset;
        if self.peek() != Some(b'"') {
            return Err(I18nError::InvalidJson(
                "Language JSON keys and leaves must be strings.".to_owned(),
            ));
        }
        self.offset += 1;

        while self.offset < self.bytes.len() {
            let byte = self.bytes[self.offset];
            self.offset += 1;
            if byte == b'\\' {
                if self.offset >= self.bytes.len() {
                    return Err(I18nError::InvalidJson(
                        "Unterminated JSON escape.".to_owned(),
                    ));
                }
                self.offset += 1;
                continue;
            }
            if byte == b'"' {
                let slice = &self.src[start..self.offset];
                return serde_json::from_str::<String>(slice).map_err(|err| {
                    I18nError::InvalidJson(format!("Invalid UTF-8 or JSON string: {err}"))
                });
            }
        }

        Err(I18nError::InvalidJson(
            "Unterminated JSON string.".to_owned(),
        ))
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.offset += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.offset).copied()
    }
}
