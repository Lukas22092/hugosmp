use crate::orders::OrderStatus::Invalid;
use azalea::inventory::Menu;
use azalea::protocol::packets::game::s_rename_item::ServerboundRenameItem;
use azalea::{
    Client,
    container::{ContainerHandleRef, WaitingForInventoryOpen},
    entity::inventory::Inventory,
    registry::item::ItemStack,
};
use tracing::debug;
use tracing::{info, instrument, trace, warn};

const CONTAINER_TIMEOUT_TICKS: usize = 20 * 10;

/// Close any menu that is still open before running a command like `/auction`
/// or `/order` that opens a new one.
///
/// The server reuses small window ids (1, 2, 3, ...). If a menu is still open
/// when the command runs, the new menu can be assigned the *same* id as the old
/// one. Then `wait_for_container_open`'s `inv.id != previous_id` check never
/// sees a change and times out. Closing the old menu first guarantees that any
/// non-zero inventory id afterwards belongs to the menu we just requested.
async fn close_open_container(client: &Client, timeout_ticks: usize) {
    let current_id = client
        .component::<Inventory>()
        .map(|inventory| inventory.id)
        .unwrap_or(0);

    if current_id == 0 {
        return;
    }

    // This sends `ServerboundContainerClose` and resets the local inventory id
    // to 0 through `ClientsideCloseContainerEvent`.
    ContainerHandleRef::new(current_id, client.clone()).close();

    // Give the client a tick or two to observe the close before we send the
    // next command.
    let mut ticks = client.get_tick_broadcaster();
    for _ in 0..timeout_ticks {
        if ticks.recv().await.is_err() {
            return;
        }
        let id = client
            .component::<Inventory>()
            .map(|inventory| inventory.id)
            .unwrap_or(0);
        if id == 0 {
            return;
        }
    }

    warn!("menu {current_id} was still open after asking the server to close it");
}

async fn wait_for_container_open(
    client: &Client,
    previous_id: i32,
    timeout_ticks: Option<usize>,
) -> Option<ContainerHandleRef> {
    let mut ticks = client.get_tick_broadcaster();
    let mut elapsed = 0usize;

    loop {
        match client.component::<azalea::entity::inventory::Inventory>() {
            Ok(inv) => {
                // Wait for the menu the command opens, not for whatever menu
                // happened to still be open when we sent it. Returning the old
                // handle makes the following clicks target a container id that
                // the server has already replaced.
                if inv.id != 0 && inv.id != previous_id {
                    return Some(ContainerHandleRef::new(inv.id, client.clone()));
                }
                trace!(
                    "waiting for container: elapsed={elapsed} inv_id={} previous_id={previous_id}",
                    inv.id
                );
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

async fn wait_ticks(client: &Client, ticks: usize) {
    let mut tick_broadcaster = client.get_tick_broadcaster();
    for _ in 0..ticks {
        match tick_broadcaster.recv().await {
            Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        }
    }
}

fn is_anvil(client: &Client) -> bool {
    let ecs = client.ecs.read();
    ecs.get::<Inventory>(client.entity)
        .and_then(|inventory| inventory.container_menu.as_deref())
        .is_some_and(|menu| matches!(menu, Menu::Anvil { .. }))
}

/// Wait for the server to open an anvil menu. Anvils are the only vanilla
/// menu with a text field, so this is how the auction price is entered.
async fn wait_for_anvil(client: &Client, timeout_ticks: usize) -> Option<ContainerHandleRef> {
    let mut ticks = client.get_tick_broadcaster();
    let mut elapsed = 0usize;

    loop {
        let anvil_id = {
            let ecs = client.ecs.read();
            ecs.get::<Inventory>(client.entity).and_then(|inventory| {
                matches!(
                    inventory.container_menu.as_deref(),
                    Some(Menu::Anvil { .. })
                )
                .then_some(inventory.id)
            })
        };
        if let Some(id) = anvil_id {
            return Some(ContainerHandleRef::new(id, client.clone()));
        }

        match ticks.recv().await {
            Ok(()) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
        }

        elapsed += 1;
        if elapsed >= timeout_ticks {
            return None;
        }
    }
}

enum AnvilOutcome {
    /// The anvil closed and the server reopened a menu, usually the
    /// create-auction form.
    Menu(ContainerHandleRef),
    /// The anvil closed without another menu opening, which means the auction
    /// was created straight from the price input.
    Closed,
}

/// Wait for the anvil to go away. The server either reopens the create-auction
/// form or closes everything after the price was accepted.
async fn wait_for_anvil_outcome(client: &Client, timeout_ticks: usize) -> Option<AnvilOutcome> {
    let mut ticks = client.get_tick_broadcaster();
    let mut elapsed = 0usize;
    let mut closed_ticks = 0usize;

    loop {
        let state = {
            let ecs = client.ecs.read();
            ecs.get::<Inventory>(client.entity).map(|inventory| {
                (
                    inventory.id,
                    matches!(
                        inventory.container_menu.as_deref(),
                        Some(Menu::Anvil { .. })
                    ),
                )
            })
        };

        if let Some((id, anvil_open)) = state {
            if !anvil_open {
                if id != 0 {
                    return Some(AnvilOutcome::Menu(ContainerHandleRef::new(
                        id,
                        client.clone(),
                    )));
                }

                // Give the server a short grace period to reopen the form
                // before assuming the auction completed without one.
                closed_ticks += 1;
                if closed_ticks >= 20 {
                    return Some(AnvilOutcome::Closed);
                }
            } else {
                closed_ticks = 0;
            }
        }

        match ticks.recv().await {
            Ok(()) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
        }

        elapsed += 1;
        if elapsed >= timeout_ticks {
            return None;
        }
    }
}

#[instrument(skip_all)]
pub async fn click_and_wait_for_menu(
    client: &Client,
    handle: &ContainerHandleRef,
    slot: usize,
    timeout_ticks: usize,
) -> Option<ContainerHandleRef> {
    click_and_wait_for_menu_inner(client, handle, slot, timeout_ticks, false).await
}

/// Like `click_and_wait_for_menu`, but only accepts a genuinely different menu
/// (new window id, or close+reopen). This avoids false positives when the
/// server refreshes the same menu's contents in place.
#[instrument(skip_all)]
pub async fn click_and_wait_for_new_menu(
    client: &Client,
    handle: &ContainerHandleRef,
    slot: usize,
    timeout_ticks: usize,
) -> Option<ContainerHandleRef> {
    click_and_wait_for_menu_inner(client, handle, slot, timeout_ticks, true).await
}

async fn click_and_wait_for_menu_inner(
    client: &Client,
    handle: &ContainerHandleRef,
    slot: usize,
    timeout_ticks: usize,
    require_new_id: bool,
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
        if !require_new_id && new_contents != old_contents {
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

    warn!("Server did not close the menu within {timeout_ticks} ticks after clicking slot {slot}");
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
impl Order {
    pub fn new(item: &'static str, amount: u64) -> Self {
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

        // Close a leftover menu so the reused window id can't hide the menu
        // this command opens.
        close_open_container(client, 40).await;

        let previous_id = client
            .component::<azalea::entity::inventory::Inventory>()
            .map(|inventory| inventory.id)
            .unwrap_or(0);

        client
            .ecs
            .write()
            .entity_mut(client.entity)
            .insert(WaitingForInventoryOpen);

        client.chat(&item_string);
        info!("Sent Chat Message: {}", item_string);

        match wait_for_container_open(client, previous_id, Some(CONTAINER_TIMEOUT_TICKS)).await {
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
    #[instrument(skip_all)]
    ///this functin has the side effect of sending /auction.
    pub async fn get_auction_handle(&self, client: &Client) -> Option<ContainerHandleRef> {
        // Try a few command variants; servers differ (/auction, /ah, /auktion).
        let candidates = [
            format!("/auction {}", self.item),
            format!("/ah {}", self.item),
            "/auction".to_string(),
            "/ah".to_string(),
        ];

        for item_string in candidates {
            // Close a leftover menu so the reused window id can't hide the menu
            // this command opens.
            close_open_container(client, 40).await;

            let previous_id = client
                .component::<azalea::entity::inventory::Inventory>()
                .map(|inventory| inventory.id)
                .unwrap_or(0);

            client
                .ecs
                .write()
                .entity_mut(client.entity)
                .insert(WaitingForInventoryOpen);

            client.chat(&item_string);
            info!("Sent Chat Message: {}", item_string);

            match wait_for_container_open(client, previous_id, Some(CONTAINER_TIMEOUT_TICKS)).await {
                Some(container) => {
                    info!(
                        "Successfully opened GUI (id: {}, title: {:?})",
                        container.id(),
                        container.title()
                    );

                    let looks_like_auction = container
                        .contents()
                        .unwrap_or_default()
                        .iter()
                        .any(|slot| format!("{slot:?}").contains("Auktion erstellen"));
                    if looks_like_auction {
                        return Some(container);
                    }

                    warn!(
                        "GUI opened by '{}' does not look like an auction menu (no 'Auktion erstellen'); trying next command",
                        item_string
                    );
                    // Close it before trying the next command.
                    close_open_container(client, 40).await;
                }
                None => {
                    warn!("Timed out waiting for GUI after command '{}'", item_string);
                }
            }
        }

        warn!("Could not open an auction menu with any known command");
        None
    }

    //TODO! in work! irgendwie geht das so bisschen aber ned viel
    #[instrument(skip_all)]
    pub async fn claim_order(&self, client: &Client) -> eyre::Result<()> {
        //self.amount-= 100; //HACK! lets for now assume we claimed 100 items! we will ned to see how many
        //we claimed after parsing.
        //client.get_inventory();

        //HACK! "click deine order twice" use bazaar state pattern!
        let handle = match self.get_order_handle(client).await {
            Some(handle) => handle,
            None => {
                warn!("error");
                return Ok(());
            }
        };
        // Every click moves us to the menu the server just opened, so each
        // follow-up click must use the handle returned by the previous one.
        let deine_orders = click_and_wait_for_menu(client, &handle, 52, 40)
            .await
            .ok_or_else(|| eyre::eyre!("Failed to open 'Deine Orders' menu"))?;

        let order_list = click_and_wait_for_menu(client, &deine_orders, 52, 40)
            .await
            .ok_or_else(|| eyre::eyre!("Failed to open the order list menu"))?;

        info!("pressed 'Deine Orders' Button twice");

        for (index, slot) in order_list.contents().unwrap_or_default().iter().enumerate() {
            debug!("Checking slot {index}: {slot:?}");
            let ItemStack::Present(item) = slot else {
                continue;
            };
            debug!("item {:#?}", item);
        }
        return Ok(());
    }
    #[instrument(skip_all)]
    pub async fn sell_inventory(&self, client: &Client) -> eyre::Result<()> {
        // Sell every matching item in the player's inventory, one auction at a time.
        // We re-open the auction flow for each item to keep state simple/reliable.
        let max_items = 64usize;
        let mut sold = 0usize;

        for i in 0..max_items {
            let Some(auction_menu) = self.get_auction_handle(client).await else {
                warn!("could not open the auction menu; not selling");
                return Ok(());
            };

            let is_auction_menu = auction_menu
                .contents()
                .unwrap_or_default()
                .iter()
                .any(|slot| format!("{slot:?}").contains("Auktion erstellen"));
            if !is_auction_menu {
                warn!(
                    "opened menu id {} title {:?} does not look like an auction menu; aborting sell",
                    auction_menu.id(),
                    auction_menu.title()
                );
                return Ok(());
            }

            // Player inventory is the bottom part of the menu contents.
            let contents = auction_menu.contents().unwrap_or_default();
            let menu_len = contents.len();
            let inv_start = menu_len.saturating_sub(36);
            let inv_slots: Vec<usize> = (inv_start..menu_len)
                .filter(|&idx| matches!(contents.get(idx), Some(ItemStack::Present(_))))
                .collect();

            if inv_slots.is_empty() {
                info!("no items left in inventory to sell (after {sold} auctions)");
                close_open_container(client, 40).await;
                return Ok(());
            }

            let item_slot = inv_slots[0];
            info!(
                "selling inventory item {}/? from slot {} ({} item stacks left in menu view)",
                i + 1,
                item_slot,
                inv_slots.len()
            );

            // Open create-auction form.
            let create_menu = click_and_wait_for_new_menu(client, &auction_menu, 53, 60)
                .await
                .ok_or_else(|| eyre::eyre!("Failed to press create auction"))?;

            let find_slot = |menu: &ContainerHandleRef, needle: &str| -> Option<usize> {
                menu.contents()
                    .unwrap_or_default()
                    .iter()
                    .enumerate()
                    .find_map(|(index, slot)| format!("{slot:?}").contains(needle).then_some(index))
            };

            // Select the item to sell by clicking its slot in the player-inventory area.
            // Some servers pre-place an item; in that case "Preis festlegen" is already visible.
            let menu_with_price_button = if find_slot(&create_menu, "Preis festlegen").is_some() {
                create_menu
            } else {
                let picked = click_and_wait_for_new_menu(client, &create_menu, item_slot, 60)
                    .await
                    .ok_or_else(|| {
                        eyre::eyre!("Failed to select inventory item at slot {item_slot}")
                    })?;
                info!("selected inventory slot {item_slot} for auction");
                picked
            };

            let Some(price_button_slot) = find_slot(&menu_with_price_button, "Preis festlegen") else {
                warn!("no 'Preis festlegen' button found; skipping this item");
                close_open_container(client, 40).await;
                continue;
            };
            info!("clicking price button slot {price_button_slot}");
            let price_menu =
                click_and_wait_for_new_menu(client, &menu_with_price_button, price_button_slot, 60)
                    .await
                    .ok_or_else(|| eyre::eyre!("Failed to open the price input"))?;
            info!(
                "price input menu opened (id: {}) title: {:?}",
                price_menu.id(),
                price_menu.title()
            );

            if !is_anvil(client) {
                warn!(
                    "expected an anvil for price input, but got menu id {} title {:?}; cannot enter price",
                    price_menu.id(),
                    price_menu.title()
                );
                close_open_container(client, 40).await;
                continue;
            }
            let anvil = price_menu;
            info!("price anvil opened (id: {})", anvil.id());

            wait_ticks(client, 2).await;
            let price = "99000";
            client.write_packet(ServerboundRenameItem {
                name: price.to_string(),
            });
            info!("typed auction price {price} into the anvil");

            wait_ticks(client, 4).await;
            if is_anvil(client) {
                anvil.left_click(2usize);
            }

            match wait_for_anvil_outcome(client, 100).await {
                Some(AnvilOutcome::Menu(confirm_menu)) => {
                    info!(
                        "back at the create-auction menu (id: {}, title: {:?})",
                        confirm_menu.id(),
                        confirm_menu.title()
                    );
                    reset_carried_item(client);

                    let confirm_slot = confirm_menu
                        .contents()
                        .unwrap_or_default()
                        .iter()
                        .enumerate()
                        .find_map(|(index, slot)| {
                            let text = format!("{slot:?}");
                            (text.contains("Angebot erstellen")
                                || text.contains("Auktion erstellen")
                                || (text.contains("Erstellen") && !text.contains("Preis festlegen")))
                                .then_some(index)
                        })
                        .unwrap_or(6);
                    info!("clicking auction confirm slot {confirm_slot}");
                    if click_and_wait_for_menu_close(client, &confirm_menu, confirm_slot, 100).await {
                        let mut leftover_id = client.component::<Inventory>().map(|inv| inv.id).unwrap_or(0);
                        if leftover_id != 0 {
                            let followup = ContainerHandleRef::new(leftover_id, client.clone());
                            info!(
                                "post-confirm menu opened (id: {}, title: {:?}); confirming",
                                followup.id(),
                                followup.title()
                            );
                            let followup_confirm = followup
                                .contents()
                                .unwrap_or_default()
                                .iter()
                                .enumerate()
                                .find_map(|(index, slot)| {
                                    let text = format!("{slot:?}");
                                    (text.contains("Bestätigen")
                                        || text.contains("Angebot erstellen")
                                        || (text.contains("Erstellen")
                                            && !text.contains("Preis festlegen")))
                                        .then_some(index)
                                })
                                .unwrap_or(6);
                            info!("clicking post-confirm slot {followup_confirm}");
                            let _ = click_and_wait_for_menu_close(client, &followup, followup_confirm, 100).await;
                            leftover_id = client.component::<Inventory>().map(|inv| inv.id).unwrap_or(0);
                            if leftover_id != 0 {
                                close_open_container(client, 40).await;
                            }
                        }
                        sold += 1;
                        info!("auction created (confirm clicked). total sold this run: {sold}");
                    } else {
                        warn!("could not confirm the auction (slot {confirm_slot})");
                        close_open_container(client, 40).await;
                    }
                }
                Some(AnvilOutcome::Closed) => {
                    reset_carried_item(client);
                    sold += 1;
                    info!("auction price accepted; menu closed. total sold this run: {sold}");
                }
                None => {
                    warn!("price anvil did not close after entering the price");
                    close_open_container(client, 40).await;
                    return Ok(());
                }
            }

            // Small pause between auctions to let server/inventory settle.
            wait_ticks(client, 10).await;
        }

        info!("sell_inventory finished; sold {sold} items (hit max loop limit)");
        Ok(())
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
    Invalid,
}
