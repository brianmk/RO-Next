//! NPC sprite path resolution.
//!
//! Most NPCs are rendered from `data\sprite\npc\<job identity>`. Two cases
//! need a fallback while the library is loaded:
//!
//! * The guild flag NPC (`JT_GUILD_FLAG`, job id 722) has no 2D guild-flag
//!   sprite in the original client data: its client actor is the 3D
//!   `Guildflag90_1.gr2` model, which this sprite renderer cannot draw. The
//!   archives do contain the 2D castle banners `1_flag_lion`/`1_flag_eagle`
//!   (`JT_1_FLAG_LION`, NPC id 973 / `JT_1_FLAG_EAGLE`, NPC id 974), so the
//!   guild flag is rendered with the same lion/eagle castle-flag sprite instead
//!   of the unrelated small `guild_skill_flag` or an invisible entity.
//! * Any other identity whose sprite is missing from the trimmed archives falls
//!   back to the default NPC sprite (the same `1_f_maria` fallback that
//!   [`super::JobIdentity::get`] documents).
//!
//! The Emperium is a monster (job id 1288), not an NPC, and is resolved by
//! [`super::monster_sprite::MonsterSprites`] through its verified alias
//! `몬스터\s_empel_1`.
//!
//! Every path is checked against the game archives (`.spr` and `.act` must
//! both exist) when the library is built, so entity creation can use the
//! resolved path directly without doing file lookups on the main thread.

use hashbrown::HashMap;
use ragnarok_packets::JobId;

use super::JobIdentity;
use crate::loaders::GameFileLoader;

/// Job id of the guild flag NPC (`JT_GUILD_FLAG` in `npcidentity.lub`).
const GUILD_FLAG_JOB_ID: u16 = 722;
/// Castle-flag sprite from the original archives (`JT_1_FLAG_LION`, NPC id
/// 973). The 3D `Guildflag90_1.gr2` actor and this 2D lion banner are the same
/// castle flag; the sprite renderer uses the 2D banner.
const GUILD_FLAG_SPRITE: &str = "npc\\1_flag_lion";
/// The eagle banner (`JT_1_FLAG_EAGLE`, NPC id 974) is the other castle-flag
/// variant in the archives and serves as the last resort.
const GUILD_FLAG_FALLBACK_SPRITE: &str = "npc\\1_flag_eagle";
/// Default NPC sprite used by `JobIdentity::get` for unknown ids.
const DEFAULT_NPC_SPRITE: &str = "npc\\1_f_maria";

pub struct NpcSprites {
    table: HashMap<JobId, String>,
}

impl NpcSprites {
    pub fn load(game_file_loader: &GameFileLoader, job_identity_table: &HashMap<JobId, JobIdentity>) -> Self {
        let mut table = HashMap::with_capacity(job_identity_table.len());

        for (job_id, identity) in job_identity_table {
            // NPC ids are the client's sub-1000 job id range; monster ids are
            // resolved by `MonsterSprites`. Skill-unit ids share the same
            // table but are never rendered as NPCs, so they are harmless here.
            if job_id.0 >= 1000 {
                continue;
            }

            let identity = identity.to_string();
            let identity = identity.trim_end_matches('\0');
            let path =
                resolve(*job_id, identity, |path| sprite_exists(game_file_loader, path)).unwrap_or_else(|| DEFAULT_NPC_SPRITE.to_string());

            table.insert(*job_id, path);
        }

        Self { table }
    }

    /// Returns a sprite path relative to `data\sprite\` (without extension).
    pub fn path(&self, job_id: JobId) -> &str {
        self.table.get(&job_id).map(String::as_str).unwrap_or(DEFAULT_NPC_SPRITE)
    }
}

/// Resolves the sprite of one NPC identity with the fallback chain documented
/// on the module. Split out so the ordering can be tested without the game
/// archives.
fn resolve(job_id: JobId, identity: &str, sprite_exists: impl Fn(&str) -> bool) -> Option<String> {
    let exact_path = format!("npc\\{identity}");

    if sprite_exists(&exact_path) {
        return Some(exact_path);
    }

    if job_id.0 == GUILD_FLAG_JOB_ID {
        for fallback in [GUILD_FLAG_SPRITE, GUILD_FLAG_FALLBACK_SPRITE] {
            if sprite_exists(fallback) {
                return Some(fallback.to_string());
            }
        }
    }

    None
}

/// Checks whether both the `.spr` and `.act` file of a sprite path exist in
/// the archives.
fn sprite_exists(game_file_loader: &GameFileLoader, path: &str) -> bool {
    let sprite_path = format!("data\\sprite\\{path}.spr").to_lowercase();
    let action_path = format!("data\\sprite\\{path}.act").to_lowercase();

    game_file_loader.file_exists(&sprite_path) && game_file_loader.file_exists(&action_path)
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::JobId;

    use super::{DEFAULT_NPC_SPRITE, GUILD_FLAG_SPRITE, resolve};

    #[test]
    fn exact_npc_sprite_is_preferred() {
        let path = resolve(JobId(4), "4_f_kafra1", |path| path == "npc\\4_f_kafra1");

        assert_eq!(path.as_deref(), Some("npc\\4_f_kafra1"));
    }

    #[test]
    fn guild_flag_falls_back_to_the_castle_banner_sprite() {
        let path = resolve(JobId(722), "GUILD_FLAG", |path| path == GUILD_FLAG_SPRITE);

        assert_eq!(path.as_deref(), Some(GUILD_FLAG_SPRITE));
    }

    #[test]
    fn guild_flag_does_not_pick_an_unrelated_missing_identity() {
        assert_eq!(resolve(JobId(722), "GUILD_FLAG", |_| false), None);
    }

    #[test]
    fn missing_non_guild_npc_identities_use_the_callers_default() {
        let path = resolve(JobId(900), "not_in_this_data_set", |_| false);

        assert_eq!(path, None, "the caller applies the default, not the resolver");
        assert!(!DEFAULT_NPC_SPRITE.is_empty());
    }

    #[test]
    #[ignore = "requires the game archives (run from the ro-next crate root, client/game_archives.ron)"]
    fn guild_flag_and_emperium_sprites_exist_in_the_archives() {
        use ragnarok_packets::JobId;

        use super::super::Library;
        use super::sprite_exists;
        use crate::loaders::GameFileLoader;

        let game_file_loader = GameFileLoader::default();
        game_file_loader.load_archives_from_settings();

        let lua_archive_existed = std::path::Path::new("lua_files.7z").exists();
        game_file_loader.load_patched_lua_files();

        let library = Library::new(&game_file_loader).expect("failed to load the game library");

        if !lua_archive_existed {
            game_file_loader.remove_patched_lua_files();
        }

        let guild_flag_path = library.npc_sprite_path(JobId(722));
        assert!(
            guild_flag_path.eq_ignore_ascii_case(GUILD_FLAG_SPRITE),
            "unexpected guild flag sprite path: {guild_flag_path}"
        );
        assert!(
            sprite_exists(&game_file_loader, guild_flag_path),
            "guild flag sprite is missing"
        );

        assert_eq!(library.monster_sprite_path(JobId(1288)), "몬스터\\s_empel_1");
        assert!(
            sprite_exists(&game_file_loader, library.monster_sprite_path(JobId(1288))),
            "emperium sprite is missing"
        );
    }
}
