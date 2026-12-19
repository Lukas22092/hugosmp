use azalea::protocol::packets::game::ClientboundContainerSetContent;
use azalea::registry::item::ItemStack;
use azalea::registry::item::components::{CustomData, CustomName, Lore};
use tracing::{debug, info};

/// Logs a readable summary of container contents from a `ContainerSetContent` packet.
/// Useful for figuring out which slot IDs correspond to which GUI buttons/items.
pub fn handle_packet(packet: &ClientboundContainerSetContent) {
    let mut non_empty = 0usize;

    for (idx, item) in packet.items.iter().enumerate() {
        let ItemStack::Present(data) = item else {
            continue;
        };
        non_empty += 1;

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

        if name.is_some() || secured.is_some() || !lore.is_empty() {
            info!(
                container_id = packet.container_id,
                slot = idx,
                kind = ?data.kind,
                count = data.count,
                name = ?name,
                secured = ?secured,
                lore = ?lore,
                "container item"
            );
        } else {
            // Keep unnamed/plain items visible at debug level for slot mapping.
            debug!(
                container_id = packet.container_id,
                slot = idx,
                kind = ?data.kind,
                count = data.count,
                "container item (no name/lore)"
            );
        }
    }

    info!(
        container_id = packet.container_id,
        total_slots = packet.items.len(),
        non_empty_slots = non_empty,
        "parsed ContainerSetContent"
    );
}
