use crate::communication::OrderStatus::Unfilled;
use azalea::Client;
use azalea::{
    inventory::{ItemStack, ItemStackData},
    registry::DataComponentKind,
};
use azalea::{prelude::*, protocol::packets::game::ClientboundGamePacket};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::sync::mpsc::Receiver;
#[derive(Clone)]
pub struct Order {
    item: &'static str,
    amount: u64,
    /// none if the price has not been resolved yet
    order_price_per_item: Option<u64>,
    /// none if the price has not been resolved yet
    auction_price_per_item: Option<u64>,
    pub status: OrderStatus,
    pub receiver: Arc<Mutex<Receiver<ClientboundGamePacket>>>, // HACK! using arc! receiver is not clone but my struct needs to be clone ahh
                                                               //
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
            status: Unfilled,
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
        {
            let mut rx = self.receiver.lock().await;
            while rx.try_recv().is_ok() {}
        }

        fn log_item(container_id: i32, slot: usize, item_stack: &ItemStack) {
            if let ItemStack::Present(ItemStackData {
                kind,
                count,
                component_patch,
            }) = item_stack
            {
                println!("container={container_id} slot={slot} kind={kind:?} count={count}");

                if let Some(custom_name) = component_patch.get_kind(DataComponentKind::CustomName) {
                    println!("  CustomName: {custom_name:?}");
                }
                if let Some(item_name) = component_patch.get_kind(DataComponentKind::ItemName) {
                    println!("  ItemName: {item_name:?}");
                }
                if let Some(lore) = component_patch.get_kind(DataComponentKind::Lore) {
                    println!("  Lore: {lore:?}");
                }
            }
        }

        bot_handle.chat("/order foo");

        loop {
            let packet = {
                let mut rx = self.receiver.lock().await;
                rx.recv().await.unwrap()
            };

            match packet {
                ClientboundGamePacket::OpenScreen(p) => {
                    println!(
                        "received OpenScreen: id={}, title={:?}",
                        p.container_id, p.title
                    );
                }
                ClientboundGamePacket::ContainerSetSlot(p) => {
                    log_item(p.container_id, p.slot as usize, &p.item_stack);
                }
                ClientboundGamePacket::ContainerSetContent(p) => {
                    println!(
                        "received ContainerSetContent for container {} ({} slots)",
                        p.container_id,
                        p.items.len()
                    );
                    for (slot, item) in p.items.iter().enumerate() {
                        log_item(p.container_id, slot, item);
                    }
                }
                _ => {}
            }
        }
    }
}
//Why resolve_order_price exits early: In your loop, OpenScreen, ContainerSetSlot, and ContainerSetContent all break; immediately on the first matching packet. A server opening a custom GUI often sends OpenScreen, then multiple ContainerSetSlot packets (one per slot), or ContainerSetContent. Breaking on the first ContainerSetSlot stops listening before later slots (or the full inventory) arrive.
