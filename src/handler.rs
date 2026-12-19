use azalea::bevy_tasks::futures_lite::io::Empty;
use azalea::inventory::Menu;
use azalea::protocol::packets::game::ClientboundContainerSetContent;
use azalea::protocol::packets::game::s_rename_item::ServerboundRenameItem;
use azalea::registry::item::ItemStack::Present;
use azalea::registry::item::components::{CustomData, CustomName, Lore};
use azalea::{
    Client,
    container::{ContainerHandleRef, WaitingForInventoryOpen},
    entity::inventory::Inventory,
    registry::item::ItemStack,
};
use tracing::debug;
use tracing::{info, instrument, trace, warn};

use crate::actions::Action::{self, SendChatMessage, SetUpBuyOrder};
use crate::orders::Utilities;
//This crate contains everything that counts as an action. Something like send a chat message

pub fn handle_packet(packet: &ClientboundContainerSetContent) {
    for (idx, item) in packet.items.iter().enumerate() {
        let ItemStack::Present(data) = item else {
            continue;
        };

        let name = data
            .component_patch
            .get::<CustomName>()
            .map(|c| c.name.to_string());

        let secured = data
            .component_patch
            .get::<CustomData>()
            .and_then(|cd| cd.0.get("PublicBukkitValues"))
            .and_then(|v| v.compound())
            .and_then(|c| c.get("minecraft:secured"))
            .and_then(|v| v.string())
            .map(|s| s.to_string());

        let lore: Vec<String> = data
            .component_patch
            .get::<Lore>()
            .map(|l| l.lines.iter().map(|t| t.to_string()).collect())
            .unwrap_or_default();

        if name.is_some() || secured.is_some() {
            info!(
                slot = idx,
                name = ?name,
                secured = ?secured,
                lore = ?lore,
                "item in ContainerSetContent"
            );
        }
    }
}
