//! FileDataIDs, the numbers WotLK Classic names textures by, to the 3.3.5a chain's paths.
//!
//! `classic_file_ids.txt` is `id path` a line, sorted by id: lowercase, backslashes, no
//! extension. `benilla-formats`'s `classic_file_ids` example writes it.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::Value;

const TABLE: &str = include_str!("classic_file_ids.txt");

/// The table's rows, ascending by id.
fn rows() -> &'static [(u32, &'static str)] {
    static ROWS: OnceLock<Vec<(u32, &str)>> = OnceLock::new();
    ROWS.get_or_init(|| {
        TABLE
            .lines()
            .filter_map(|line| {
                let (id, path) = line.split_once(' ')?;
                Some((id.parse().ok()?, path))
            })
            .collect()
    })
}

/// The path of FileDataID `id`.
pub(crate) fn path(id: u32) -> Option<&'static str> {
    let rows = rows();
    let i = rows.binary_search_by_key(&id, |r| r.0).ok()?;
    Some(rows[i].1)
}

/// The FileDataID of `path`: any case, either slash, `.blp` optional.
pub(crate) fn id(path: &str) -> Option<u32> {
    static IDS: OnceLock<HashMap<&str, u32>> = OnceLock::new();
    let ids = IDS.get_or_init(|| rows().iter().map(|&(id, path)| (path, id)).collect());
    let mut key = path.to_ascii_lowercase().replace('/', "\\");
    if key.ends_with(".blp") {
        key.truncate(key.len() - ".blp".len());
    }
    ids.get(key.as_str()).copied()
}

/// Whether `n` is large enough to be a FileDataID: from the table's first row up. A smaller number
/// keeps its 3.3.5a meaning, a red channel or a file's name.
fn in_range(n: f64) -> bool {
    let first = rows().first().map_or(u32::MAX, |r| r.0);
    n >= f64::from(first) && n <= f64::from(u32::MAX)
}

/// A Lua number as a FileDataID: whole and in the ids' range.
pub(crate) fn number(value: &Value) -> Option<u32> {
    let n = match value {
        Value::Integer(i) => *i as f64,
        Value::Number(n) => *n,
        _ => return None,
    };
    (n.fract() == 0.0 && in_range(n)).then_some(n as u32)
}

/// A texture argument that names a FileDataID: a [`number`] with no `green` beside it, so the
/// `(r, g, b)` colour form is none. The inner `None` is an id the table lacks.
pub(crate) fn texture_arg(value: &Value, green: &Value) -> Option<Option<&'static str>> {
    let colour = match green {
        Value::Integer(_) | Value::Number(_) => true,
        Value::String(s) => s.to_str().is_ok_and(|s| s.parse::<f32>().is_ok()),
        _ => false,
    };
    number(value).filter(|_| !colour).map(path)
}

#[cfg(test)]
mod tests;
