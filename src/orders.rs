use azalea::{
    Client,
    container::{ContainerHandleRef, WaitingForInventoryOpen},
    entity::inventory::Inventory,
    registry::item::ItemStack,
};
use tracing::{instrument, trace, warn, info};

use crate::orders::OrderStatus::Invalid;

const CONTAINER_TIMEOUT_TICKS: usize = 20 * 10;

async fn wait_for_container_open(
    client: &Client,
    timeout_ticks: Option<usize>,
) -> Option<ContainerHandleRef> {
    let mut ticks = client.get_tick_broadcaster();
    let mut elapsed = 0usize;

    loop {
        match client.component::<azalea::entity::inventory::Inventory>() {
            Ok(inv) => {
                if inv.id != 0 {
                    return Some(ContainerHandleRef::new(inv.id, client.clone()));
                }
                trace!("waiting for container: elapsed={elapsed} inv_id=0");
            }
            Err(err) => {
                trace!("waiting for container: elapsed={elapsed} inventory missing: {err:?}");
            }
        }

        match ticks.recv().await {
            Ok(()) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                continue;
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
        }

        elapsed += 1;
        if timeout_ticks.is_some_and(|t| elapsed >= t) {
            return None;
        }
    }
}

/// Azalea's `ContainerSetContent` handler doesn't apply `carried_item`, so the
/// local cursor can still hold the item we clicked after the server opened a
/// new menu. Clear it to keep later clicks in sync with the server.
fn reset_carried_item(client: &Client) {
    let mut ecs = client.ecs.write();
    if let Some(mut inventory) = ecs.get_mut::<Inventory>(client.entity) {
        inventory.carried = ItemStack::Empty;
    }
}

#[instrument(skip_all)]
pub async fn click_and_wait_for_menu(
    client: &Client,
    handle: &ContainerHandleRef,
    slot: usize,
    timeout_ticks: usize,
) -> Option<ContainerHandleRef> {
    let old_id = handle.id();
    let old_contents = handle.contents().unwrap_or_default();

    client
        .ecs
        .write()
        .entity_mut(client.entity)
        .insert(WaitingForInventoryOpen);

    handle.left_click(slot);

    let mut server_resynced = false;
    let mut server_closed_menu = false;
    let mut ticks = client.get_tick_broadcaster();
    let mut elapsed = 0usize;
    while elapsed < timeout_ticks {
        match ticks.recv().await {
            Ok(()) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
        }
        elapsed += 1;

        // Read everything under a single ECS read lock. Taking a second read
        // lock while the first is still held can deadlock: parking_lot gives a
        // waiting writer priority, and the game loop is constantly waiting to
        // write to the ECS.
        let (inventory_id, still_waiting, new_contents) = {
            let ecs = client.ecs.read();
            let Some(inventory) = ecs.get::<Inventory>(client.entity) else {
                continue;
            };
            (
                inventory.id,
                ecs.get::<WaitingForInventoryOpen>(client.entity).is_some(),
                inventory
                    .container_menu
                    .as_ref()
                    .map(|menu| menu.contents())
                    .unwrap_or_default(),
            )
        };

        if inventory_id == 0 {
            // The menu was closed (for example because a sign editor opened).
            // Keep waiting for the server to open the next menu.
            server_closed_menu = true;
            continue;
        }

        // A new window id always means the server opened a different menu.
        if inventory_id != old_id {
            reset_carried_item(client);
            return Some(ContainerHandleRef::new(inventory_id, client.clone()));
        }

        if still_waiting {
            // Only the local prediction changed so far.
            continue;
        }

        // The server updated the same menu in place (for example a page
        // switch). If the contents actually changed, that is our result.
        if new_contents != old_contents {
            return Some(ContainerHandleRef::new(inventory_id, client.clone()));
        }

        server_resynced = true;
        // The click was probably rejected, but a tab switch may still open a
        // new window on the next tick, so keep waiting.
    }

    if server_closed_menu {
        warn!(
            "Server closed the menu after clicking slot {slot}, but no new menu appeared within {timeout_ticks} ticks"
        );
    } else if server_resynced {
        warn!(
            "Server only resynced the same menu after clicking slot {slot}; the click was probably rejected"
        );
    } else {
        warn!(
            "Server did not send a menu update within {timeout_ticks} ticks after clicking slot {slot}"
        );
    }
    None
}

/// Click a button that is expected to close the current menu, such as the final
/// `Order aufgeben` confirmation. Returns `true` if the server closed the menu
/// or moved to a different menu within the timeout.
#[instrument(skip_all)]
pub async fn click_and_wait_for_menu_close(
    client: &Client,
    handle: &ContainerHandleRef,
    slot: usize,
    timeout_ticks: usize,
) -> bool {
    let old_id = handle.id();

    client
        .ecs
        .write()
        .entity_mut(client.entity)
        .insert(WaitingForInventoryOpen);

    handle.left_click(slot);

    let mut ticks = client.get_tick_broadcaster();
    let mut elapsed = 0usize;
    while elapsed < timeout_ticks {
        match ticks.recv().await {
            Ok(()) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return false,
        }
        elapsed += 1;

        let inventory_id = {
            let ecs = client.ecs.read();
            ecs.get::<Inventory>(client.entity)
                .map(|inventory| inventory.id)
        };

        match inventory_id {
            Some(0) => {
                reset_carried_item(client);
                return true;
            }
            Some(id) if id != old_id => {
                // The click was accepted, but the server opened another menu
                // instead of just closing the current one.
                reset_carried_item(client);
                info!("server moved from menu {old_id} to menu {id} after clicking slot {slot}");
                return true;
            }
            _ => {}
        }
    }

    warn!(
        "Server did not close the menu within {timeout_ticks} ticks after clicking slot {slot}"
    );
    false
}

#[derive(Clone, Debug)]
pub struct Order {
    item: &'static str,
    amount: u64,
    /// Price to offer per item when creating the order.
    price_per_item: u64,
    /// none if the price has not been resolved yet
    #[allow(dead_code)]
    order_price_per_item: Option<u64>,
    /// none if the price has not been resolved yet
    #[allow(dead_code)]
    auction_price_per_item: Option<u64>,
    pub status: OrderStatus,
}
impl Order
{
    pub fn new(item : &'static str, amount : u64) -> Self
    {
        Self {
            item,
            amount,
            price_per_item: 1,
            order_price_per_item: None,
            auction_price_per_item: None,
            status: Invalid,
        }
    }

    pub fn item(&self) -> &'static str {
        self.item
    }

    pub fn amount(&self) -> u64 {
        self.amount
    }

    pub fn price_per_item(&self) -> u64 {
        self.price_per_item
    }

    pub fn with_price_per_item(mut self, price_per_item: u64) -> Self {
        self.price_per_item = price_per_item;
        self
    }

    #[instrument(skip_all)]
    pub async fn get_order_handle(&self, client: &Client) -> Option<ContainerHandleRef> {
        let item_string = format!("/order {}", self.item);
        client
            .ecs
            .write()
            .entity_mut(client.entity)
            .insert(WaitingForInventoryOpen);

        client.chat(&item_string);
        info!("Sent Chat Message: {}", item_string);

        match wait_for_container_open(client, Some(CONTAINER_TIMEOUT_TICKS)).await {
            Some(container) => {
                info!("Successfully opened GUI (id: {})", container.id());
                Some(container)
            }
            None => {
                warn!("Timed out waiting for GUI after command");
                None
            }
        }
    }








}

#[derive(Clone, Debug)]
pub enum OrderStatus {
    /// an unfilled order has no items to be claimed
    Unfilled,
    /// A partly filled order is waiting to be sold
    PartlyFilled,
    /// Completely flipped and ready to be removed from the queue.
    Handled,
    /// Not yet created
    Invalid
}


