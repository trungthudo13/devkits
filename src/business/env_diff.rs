//! Literal `key=value` parsing and per-key reconciliation of two environment files.
use std::collections::HashMap;

use super::documents::MAX_INPUT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    pub value: String,
}

/// Preserve values verbatim. Duplicate keys use their last value and first position.
pub fn parse(input: &str) -> Result<Vec<Property>, String> {
    if input.len() > MAX_INPUT {
        return Err("File exceeds the 2 MiB limit.".into());
    }
    let mut properties: Vec<Property> = Vec::new();
    let mut positions = HashMap::<&str, usize>::new();
    for (index, line) in input
        .strip_prefix('\u{feff}')
        .unwrap_or(input)
        .lines()
        .enumerate()
    {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with(['#', '!']) {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("Line {}: expected key=value.", index + 1))?;
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("Line {}: key must not be empty.", index + 1));
        }
        if line.contains(['\0', '\r']) {
            return Err(format!("Line {}: unexpected control character.", index + 1));
        }
        if let Some(&position) = positions.get(key) {
            properties[position].value = value.into();
        } else {
            positions.insert(key, properties.len());
            properties.push(Property {
                key: key.into(),
                value: value.into(),
            });
        }
    }
    Ok(properties)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    File1,
    File2,
}

impl Source {
    pub fn index(self) -> usize {
        match self {
            Self::File1 => 0,
            Self::File2 => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvRow {
    pub key: String,
    pub values: [Option<String>; 2],
    pub selected: Source,
    pub value: String,
}

impl EnvRow {
    pub fn source_value(&self, source: Source) -> &str {
        self.values[source.index()].as_deref().unwrap_or_default()
    }

    pub fn select(&mut self, source: Source) {
        self.selected = source;
        self.value = self.source_value(source).into();
    }
}

/// Keep File 1's order, append File 2-only keys, and always default to File 1.
pub fn reconcile(file1: &[Property], file2: &[Property]) -> Vec<EnvRow> {
    let mut rows: Vec<EnvRow> = Vec::new();
    let mut positions = HashMap::new();
    for (source, properties) in [(Source::File1, file1), (Source::File2, file2)] {
        for property in properties {
            let position = *positions.entry(property.key.as_str()).or_insert_with(|| {
                rows.push(EnvRow {
                    key: property.key.clone(),
                    values: [None, None],
                    selected: Source::File1,
                    value: String::new(),
                });
                rows.len() - 1
            });
            rows[position].values[source.index()] = Some(property.value.clone());
        }
    }
    for row in &mut rows {
        row.select(Source::File1);
    }
    rows
}

/// Export the edited Result column, omitting blank and unquoted null values.
pub fn serialize(rows: &[EnvRow]) -> String {
    let mut output = String::new();
    for row in rows {
        let value = row.value.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("null") {
            continue;
        }
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(&row.key);
        output.push('=');
        output.push_str(&row.value);
    }
    output
}
