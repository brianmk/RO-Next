//! Dump every ground and building texture referenced by a map.
//!
//! First step of the HD world-texture pipeline: resolves the map's `.rsw`,
//! `.gnd` and `.rsm` texture references and writes the original files into an
//! output directory, ready for upscaling.
//!
//! Run from the `ro-next` crate directory (where the game archives live):
//!
//! ```text
//! cargo run -p ro-next --bin world_textures -- prontera /tmp/hd-src/prontera
//! ```

use std::path::PathBuf;

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let map = arguments.next().ok_or("usage: world_textures <map> <output-dir>")?;

    // `--raw <archive-path> <output-file>` dumps one file (used for format
    // inspection while building the pipeline).
    if map == "--raw" {
        let path = arguments.next().ok_or("usage: world_textures --raw <archive-path> <output-file>")?;
        let output = arguments.next().ok_or("usage: world_textures --raw <archive-path> <output-file>")?;
        let bytes = ro_next::tools::read_game_file(&path)?;
        std::fs::write(&output, &bytes).map_err(|error| format!("{output}: {error}"))?;
        println!("wrote {output} ({} bytes)", bytes.len());
        return Ok(());
    }

    let output = PathBuf::from(arguments.next().ok_or("usage: world_textures <map> <output-dir>")?);

    let dump = ro_next::tools::dump_world_textures(&map, &output)?;

    println!(
        "map {}: {} ground textures, {} models, {} model texture entries",
        dump.map, dump.ground_textures, dump.models, dump.model_texture_entries
    );
    println!(
        "wrote {}/{} unique textures ({:.1} MiB) to {}",
        dump.written,
        dump.unique_textures,
        dump.total_bytes as f64 / (1024.0 * 1024.0),
        output.display()
    );

    Ok(())
}
