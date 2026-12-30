//! Writes the FileDataID table the Classic addon API resolves numeric textures with: every
//! interface `.blp` of a community listfile (`id;path`) that the patch chain holds.
//! `cargo run -p benilla-formats --example classic_file_ids -- <listfile.csv> [out.txt]`
//! The default output is `crates/benilla-ui/src/script/classic_file_ids.txt`.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

fn main() -> anyhow::Result<()> {
    let listfile = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: classic_file_ids <listfile.csv> [out.txt]"))?;
    let out = std::env::args().nth(2).unwrap_or_else(|| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../benilla-ui/src/script/classic_file_ids.txt"
        )
        .into()
    });
    let data = benilla_formats::wow_data().expect("no WoW install found (set $WOW_DATA)");
    let chain = benilla_formats::open_chain(&data)?;

    let mut rows = BTreeMap::new();
    for line in std::io::BufReader::new(std::fs::File::open(listfile)?).lines() {
        let line = line?;
        let Some((id, path)) = line.trim_end().split_once(';') else {
            continue;
        };
        let Ok(id) = id.parse::<u32>() else {
            continue;
        };
        let path = path.to_ascii_lowercase().replace('/', "\\");
        let wanted = path.starts_with("interface\\") || path == "tileset\\generic\\checkers.blp";
        let Some(stem) = path.strip_suffix(".blp").filter(|_| wanted) else {
            continue;
        };
        if chain.contains(&path) {
            rows.insert(id, stem.to_string());
        }
    }

    let mut file = std::io::BufWriter::new(std::fs::File::create(&out)?);
    for (id, path) in &rows {
        writeln!(file, "{id} {path}")?;
    }
    file.flush()?;
    println!("{} rows to {out}", rows.len());
    Ok(())
}
