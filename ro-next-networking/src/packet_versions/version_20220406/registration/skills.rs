//! skills packet registrations.

use super::*;

pub(crate) fn register_skills<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: SkillInfoUpdatePacket| {
        let SkillInfoUpdatePacket {
            skill_id,
            skill_type,
            skill_level,
            spell_point_cost,
            attack_range,
            upgradable,
        } = packet;
        NetworkEvent::UpdateSkillInfo {
            skill_id,
            skill_type,
            skill_level,
            spell_point_cost,
            attack_range,
            upgradable: upgradable != 0,
        }
    })?;

    packet_handler.register(|packet: AddSkillPacket| {
        let AddSkillPacket { skill_information } = packet;
        NetworkEvent::AddSkill { skill_information }
    })?;

    packet_handler.register(|packet: UpdateSkillTreePacket| {
        let UpdateSkillTreePacket { skill_information } = packet;
        NetworkEvent::SkillTree { skill_information }
    })?;

    packet_handler.register(|packet: DisplaySkillCooldownPacket| NetworkEvent::SkillCooldown {
        skill_id: packet.skill_id,
        until: packet.until,
    })?;

    packet_handler.register(|packet: RequestPlayerAttackFailedPacket| {
        let RequestPlayerAttackFailedPacket {
            target_entity_id,
            target_position,
            player_position,
            attack_range,
        } = packet;

        NetworkEvent::AttackFailed {
            target_entity_id,
            target_position,
            player_position,
            attack_range,
        }
    })?;

    packet_handler.register(|packet: DamagePacket1| match packet.damage_type {
        DamageType::Damage => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            // `damage2` of `ZC_NOTIFY_ACT3`/`ZC_NOTIFY_ACT`: the official
            // `extraDamage` damage message (`RenderObject.cpp:3700`,
            // `:3856-3877`); `0` means no off-hand hit.
            damage_amount_2: (packet.damage_amount_2 > 0).then_some(packet.damage_amount_2 as usize),
            hit_count: packet.number_of_hits,
            attack_duration: packet.attack_duration,
            is_critical: false,
            blue_damage: false,
            skill_id: None,
            skill_start_tick: None,
            lucky_dodge: false,
        }),
        DamageType::CriticalHit => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            // `damage2` of `ZC_NOTIFY_ACT3`/`ZC_NOTIFY_ACT`: the official
            // `extraDamage` damage message (`RenderObject.cpp:3700`,
            // `:3856-3877`); `0` means no off-hand hit.
            damage_amount_2: (packet.damage_amount_2 > 0).then_some(packet.damage_amount_2 as usize),
            hit_count: packet.number_of_hits,
            attack_duration: packet.attack_duration,
            is_critical: true,
            blue_damage: false,
            skill_id: None,
            skill_start_tick: None,
            lucky_dodge: false,
        }),
        // rAthena `DMG_LUCY_DODGE` (11): the defender's LUK made the blow
        // miss. The official `id == 94` branch shows the lucky clover on the
        // defender and skips the miss number and hit feedback
        // (`RenderObject.cpp:3722-3725`, `GameObject.cpp:1338-1344`).
        DamageType::LuckyDodge => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: None,
            damage_amount_2: None,
            hit_count: packet.number_of_hits,
            attack_duration: packet.attack_duration,
            is_critical: false,
            blue_damage: false,
            skill_id: None,
            skill_start_tick: None,
            lucky_dodge: true,
        }),
        DamageType::PickUpItem => Some(NetworkEvent::EntityPickUpItem {
            entity_id: packet.source_entity_id,
            item_entity_id: packet.destination_entity_id,
        }),
        // `clif_sitting`/`clif_standing` only fill in the source id; the target id
        // of the packet stays 0, so the sitting entity is the source.
        DamageType::SitDown => Some(NetworkEvent::PlayerSitDown {
            entity_id: packet.source_entity_id,
        }),
        DamageType::StandUp => Some(NetworkEvent::PlayerStandUp {
            entity_id: packet.source_entity_id,
        }),
        _ => None,
    })?;

    packet_handler.register(|packet: DamagePacket3| match packet.damage_type {
        DamageType::Damage => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            // `damage2` of `ZC_NOTIFY_ACT3`/`ZC_NOTIFY_ACT`: the official
            // `extraDamage` damage message (`RenderObject.cpp:3700`,
            // `:3856-3877`); `0` means no off-hand hit.
            damage_amount_2: (packet.damage_amount_2 > 0).then_some(packet.damage_amount_2 as usize),
            hit_count: packet.number_of_hits,
            attack_duration: packet.attack_duration,
            is_critical: false,
            blue_damage: packet.is_special_damage != 0,
            skill_id: None,
            skill_start_tick: None,
            lucky_dodge: false,
        }),
        DamageType::CriticalHit => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            // `damage2` of `ZC_NOTIFY_ACT3`/`ZC_NOTIFY_ACT`: the official
            // `extraDamage` damage message (`RenderObject.cpp:3700`,
            // `:3856-3877`); `0` means no off-hand hit.
            damage_amount_2: (packet.damage_amount_2 > 0).then_some(packet.damage_amount_2 as usize),
            hit_count: packet.number_of_hits,
            attack_duration: packet.attack_duration,
            is_critical: true,
            blue_damage: packet.is_special_damage != 0,
            skill_id: None,
            skill_start_tick: None,
            lucky_dodge: false,
        }),
        // rAthena `DMG_LUCY_DODGE` (11): the defender's LUK made the blow
        // miss. The official `id == 94` branch shows the lucky clover on the
        // defender and skips the miss number and hit feedback
        // (`RenderObject.cpp:3722-3725`, `GameObject.cpp:1338-1344`).
        DamageType::LuckyDodge => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: None,
            damage_amount_2: None,
            hit_count: packet.number_of_hits,
            attack_duration: packet.attack_duration,
            is_critical: false,
            blue_damage: packet.is_special_damage != 0,
            skill_id: None,
            skill_start_tick: None,
            lucky_dodge: true,
        }),
        DamageType::PickUpItem => Some(NetworkEvent::EntityPickUpItem {
            entity_id: packet.source_entity_id,
            item_entity_id: packet.destination_entity_id,
        }),
        // `clif_sitting`/`clif_standing` only fill in the source id; the target id
        // of the packet stays 0, so the sitting entity is the source.
        DamageType::SitDown => Some(NetworkEvent::PlayerSitDown {
            entity_id: packet.source_entity_id,
        }),
        DamageType::StandUp => Some(NetworkEvent::PlayerStandUp {
            entity_id: packet.source_entity_id,
        }),
        _ => None,
    })?;

    packet_handler.register(|packet: AutoRunSkillPacket| NetworkEvent::AutoRunSkill {
        skill_id: packet.skill_id,
        skill_level: SkillLevel(packet.skill_level),
    })?;

    packet_handler.register(|packet: UseSkillAckPacket2019| {
        let UseSkillAckPacket2019 {
            source_entity_id,
            destination_entity_id,
            position,
            skill_id,
            element,
            delay_time,
            disposable: _,
            attack_motion_time,
        } = packet;

        NetworkEvent::SkillCast {
            source_entity_id,
            destination_entity_id,
            position,
            skill_id,
            element,
            cast_time: delay_time,
            attack_motion_time,
        }
    })?;

    packet_handler.register(|packet: SkillCastCancelPacket| NetworkEvent::SkillCastCancelled {
        entity_id: packet.entity_id,
    })?;

    packet_handler.register(|packet: ToUseSkillSuccessPacket| NetworkEvent::SkillUseFailed {
        skill_id: packet.skill_id,
        cause: packet.cause,
    })?;

    packet_handler.register(|packet: NotifyGroundSkillPacket| {
        let NotifyGroundSkillPacket {
            skill_id,
            entity_id,
            level,
            position,
            start_time: _,
        } = packet;

        NetworkEvent::SkillGroundCast {
            entity_id,
            skill_id,
            level: level.0,
            position,
        }
    })?;

    packet_handler.register(|packet: UpdateSkillPacket| {
        let UpdateSkillPacket {
            skill_id,
            skill_level,
            spell_point_cost,
            attack_range,
            upgradable,
        } = packet;

        NetworkEvent::UpdateSkill {
            skill_id,
            skill_level,
            spell_point_cost,
            attack_range,
            upgradable: upgradable != 0,
        }
    })?;

    packet_handler.register(|packet: RemoveSkillPacket| NetworkEvent::RemoveSkill { skill_id: packet.skill_id })?;

    // `ZC_BLADESTOP` (0x01D1, `clif_bladestop`): the Blade Stop caster roots
    // the attacker until the status ends.
    packet_handler.register(|packet: BladeStopPacket| NetworkEvent::ActorPairFreeze {
        first_entity_id: packet.first_entity_id,
        second_entity_id: packet.second_entity_id,
        active: packet.active != 0,
    })?;

    packet_handler.register(|packet: SkillLevelUpdatePacket| NetworkEvent::SkillLevelChanged {
        skill_id: packet.skill_id,
        skill_level: packet.skill_level,
    })?;

    Ok(())
}
