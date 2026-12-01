use azalea::Client;
use azalea::{
    container::ContainerHandleRef,
    inventory::{
        ItemStack,
        components::{CustomName, ItemName},
    },
    protocol::packets::game::ClientboundGamePacket,
};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::sync::mpsc::Receiver;

/// Chat command that opens the order creation GUI.
const ORDER_COMMAND: &str = "/order foo";
/// Label of the button that opens the actual order form.
const CREATE_ORDER_LABEL: &str = "order erstellen";

#[derive(Clone)]
pub struct Order {
    item: &'static str,
    amount: u64,
    /// none if the price has not been resolved yet
    order_price_per_item: Option<u64>,
    /// none if the price has not been resolved yet
    auction_price_per_item: Option<u64>,
    pub status: OrderStatus,
    // HACK! using Arc because Receiver is not Clone but this struct needs to be Clone
    pub receiver: Arc<Mutex<Receiver<ClientboundGamePacket>>>,
}

#[derive(Clone)]
pub enum OrderStatus {
    /// an unfilled order has no items to be claimed
    Unfilled,
    /// A partly filled order is waiting to be sold
    PartlyFilled,
    /// Completely flipped and ready to be removed from the queue.
    Handled,
}

pub enum OrderPriceStrategy {
    /// i want my order to fill the fastest. I will outbid everyone else
    BestPrice,
    /// taking half of the current best offer
    HalfBestPrice,
    /// take the amount of filled items in each order and divide it by the price.
    WeightedAverage,

    UseDatabase, // TODO! when (and if) we have a databse setup
}

impl Order {
    pub fn new(item: &'static str, amount: u64, receiver: Receiver<ClientboundGamePacket>) -> Self {
        Self {
            item,
            amount,
            status: OrderStatus::Unfilled,
            order_price_per_item: None,
            auction_price_per_item: None,
            receiver: Arc::new(Mutex::new(receiver)),
        }
    }

    pub fn resolve_auction_price(
        &mut self,
        _bot_handle: &Client,
        _receiver: Receiver<ClientboundGamePacket>,
    ) {
    }

    pub async fn resolve_order_price(&mut self, bot_handle: &Client) {
        self.discard_pending_packets().await;
        bot_handle.chat(ORDER_COMMAND);

        let mut clicked_create_order = false;
        while let Some(packet) = self.next_packet().await {
            match packet {
                ClientboundGamePacket::OpenScreen(p) => {
                    println!(
                        "received OpenScreen: id={}, title={:?}",
                        p.container_id, p.title
                    );
                }
                ClientboundGamePacket::ContainerSetSlot(p) => {
                    let slot = usize::from(p.slot);
                    log_item(p.container_id, slot, &p.item_stack);

                    if !clicked_create_order
                        && p.container_id != 0
                        && is_create_order_button(&p.item_stack)
                    {
                        click_create_order_button(bot_handle, p.container_id, slot);
                        clicked_create_order = true;
                    }
                }
                ClientboundGamePacket::ContainerSetContent(p) => {
                    log_container_contents(p.container_id, &p.items);

                    if !clicked_create_order
                        && let Some(slot) = find_create_order_slot(&p.items)
                    {
                        click_create_order_button(bot_handle, p.container_id, slot);
                        clicked_create_order = true;
                    }
                }
                _ => {}
            }
        }
    }

    async fn discard_pending_packets(&self) {
        let mut rx = self.receiver.lock().await;
        while rx.try_recv().is_ok() {}
    }

    async fn next_packet(&self) -> Option<ClientboundGamePacket> {
        self.receiver.lock().await.recv().await
    }
}

fn plain_name(item_stack: &ItemStack) -> Option<String> {
    let data = item_stack.as_present()?;
    data.component_patch
        .get::<CustomName>()
        .map(|custom_name| custom_name.name.to_string())
        .or_else(|| {
            data.component_patch
                .get::<ItemName>()
                .map(|item_name| item_name.name.to_string())
        })
}

fn is_create_order_button(item_stack: &ItemStack) -> bool {
    plain_name(item_stack).is_some_and(|name| name.to_lowercase().contains(CREATE_ORDER_LABEL))
}

fn find_create_order_slot(items: &[ItemStack]) -> Option<usize> {
    items.iter().position(is_create_order_button)
}

fn log_item(container_id: i32, slot: usize, item_stack: &ItemStack) {
    if let Some(data) = item_stack.as_present() {
        let name = plain_name(item_stack).unwrap_or_else(|| format!("{:?}", data.kind));
        println!(
            "container={container_id} slot={slot} kind={:?} count={} name={name:?}",
            data.kind, data.count
        );
    }
}

fn log_container_contents(container_id: i32, items: &[ItemStack]) {
    println!(
        "received ContainerSetContent for container {} ({} slots)",
        container_id,
        items.len()
    );
    for (slot, item) in items.iter().enumerate() {
        log_item(container_id, slot, item);
    }
}

fn click_create_order_button(bot_handle: &Client, container_id: i32, slot: usize) {
    println!(">>> clicking \"Order erstellen\" at slot {slot}");
    ContainerHandleRef::new(container_id, bot_handle.clone()).left_click(slot);
}
