use std::sync::Arc;
mod communication;
use azalea::{prelude::*, protocol::packets::game::ClientboundGamePacket};
use communication::*;
use tokio::sync::Mutex;
use tokio::sync::mpsc::{self, Receiver, Sender};

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::microsoft("beispielacc1@gmx.de").await.unwrap();
    let (tx, mut rx) = mpsc::channel::<ClientboundGamePacket>(100);
    let order: Order = Order::new("packed ice", 32, rx);

    let initial_state = State {
        messages_received: Arc::default(),
        sender: tx,
        order,
    };

    ClientBuilder::new()
        .set_handler(handle)
        .set_state(initial_state)
        .start(account, "hugosmp.net")
        .await
}

#[derive(Clone, Component)]
pub struct State {
    pub messages_received: Arc<Mutex<usize>>,
    pub sender: Sender<ClientboundGamePacket>,
    pub order: Order,
}
impl Default for State {
    fn default() -> Self {
        let (sender, _receiver) = mpsc::channel::<ClientboundGamePacket>(100);
        Self {
            messages_received: Arc::default(),
            sender,
            order: Order::new("", 0, _receiver),
        }
    }
}

async fn handle(bot: Client, event: Event, mut state: State) -> eyre::Result<()> {
    match event {
        Event::Spawn => {
            println!("spawned");
            state.order.resolve_order_price(&bot).await;
            println!("spawned done?");
        }
        Event::Packet(packet) => match packet.as_ref() {
            ClientboundGamePacket::OpenScreen(p) => {
                println!(
                    "opened OpenScreen: id={}, title={:?}",
                    p.container_id, p.title
                );
                let _ = state.sender.try_send(packet.as_ref().clone());
            }
            ClientboundGamePacket::ContainerSetContent(p) => {
                println!(
                    "ContainerSetContent {} content ({} slots): {:#?}",
                    p.container_id,
                    p.items.len(),
                    p.items
                );
                let _ = state.sender.try_send(packet.as_ref().clone());
            }
            ClientboundGamePacket::ContainerSetSlot(p) => {
                println!(
                    "ContainerSetSlot {} slot {} updated: {:#?}",
                    p.container_id, p.slot, p.item_stack
                );
                let _ = state.sender.try_send(packet.as_ref().clone());
            }
            _ => {}
        },
        _ => {}
    }

    Ok(())
}
