use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
mod orders;
use crate::fmt::format::FmtSpan;
use crate::gui::*;
use azalea::prelude::*;
use azalea::protocol::packets::game::{
    ClientboundGamePacket, s_sign_update::ServerboundSignUpdate,
};
use azalea::registry::item::ItemStack;
use orders::*;
use tokio::sync::Mutex;
use tracing::{debug, info, trace, warn};
use tracing_subscriber::{EnvFilter, fmt};

mod gui;
mod handler;

#[derive(Default)]
struct GameState {
    order_gui: OrderGUI,
    auction_gui: AuctionGUI,
}
impl GameState {
    pub fn new() -> Self {
        Self {
            order_gui: OrderGUI::new(),
            auction_gui: AuctionGUI::new(),
        }
    }
}

use tracing_subscriber::{Layer, Registry, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> AppExit {
    // azalea attaches a `std::backtrace::Backtrace` to every packet decode
    // error and prints it from the error's `Debug` impl. Symbolizing thousands
    // of those backtraces runs on the game-loop thread and stalls it long
    // enough that the client misses keepalives and gets disconnected mid-menu,
    // which then makes the order/auction flows time out. `RUST_LIB_BACKTRACE`
    // only affects library backtrace capture, so panic backtraces are left
    // untouched. Set it before azalea captures its first backtrace.
    if std::env::var_os("RUST_LIB_BACKTRACE").is_none() {
        // SAFETY: this runs at the very start of `main`, before any azalea code
        // or task that captures a backtrace is running.
        unsafe { std::env::set_var("RUST_LIB_BACKTRACE", "0") };
    }

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(
            "info,mc=debug,azalea=warn,azalea_core=warn,azalea_entity=warn,azalea_protocol=warn,azalea_client::plugins::packet::game::events=trace",
        )
    });

    let file_appender = tracing_appender::rolling::daily("logs", "bot.log");
    let (non_blocking_file, _guard) = tracing_appender::non_blocking(file_appender);

    let stdout_layer = fmt::layer()
        .with_span_events(FmtSpan::ENTER | FmtSpan::EXIT)
        .with_filter(filter.clone());

    let file_layer = fmt::layer()
        .with_writer(non_blocking_file)
        .with_ansi(false)
        .with_span_events(FmtSpan::ENTER | FmtSpan::EXIT)
        .with_filter(filter);

    Registry::default()
        .with(stdout_layer)
        .with(file_layer)
        .init();

    let account = Account::microsoft("beispielacc1@gmx.de").await.unwrap();
    let state = GameState::new();
    tracing::info!("Logged in with Account  {}", account.username());

    let order: Order = Order::new("packed ice", 100).with_price_per_item(41);
    let initial_state = State {
        messages_received: Arc::default(),
        order,
        order_started: Arc::default(),
        sign_stage: Arc::new(AtomicU8::new(SignStage::Search as u8)),
        game_state: Arc::new(state),
    };

    ClientBuilder::new()
        .set_handler(handle)
        .set_state(initial_state)
        .start(account, "hugosmp.net")
        .await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SignStage {
    /// Item search query, opened by the "Search" button.
    Search = 0,
    /// Amount of items to order, opened by clicking the result item.
    Amount = 1,
    /// Price to pay per item, opened after submitting the amount.
    Price = 2,
    /// No more sign editors expected for this order.
    Done = 3,
}

impl SignStage {
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Search,
            1 => Self::Amount,
            2 => Self::Price,
            _ => Self::Done,
        }
    }
}

#[derive(Clone, Component)]
pub struct State {
    pub messages_received: Arc<Mutex<usize>>,
    pub order: Order,
    pub order_started: Arc<AtomicBool>,
    pub sign_stage: Arc<AtomicU8>,
    pub game_state: Arc<GameState>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            messages_received: Arc::default(),
            order: Order::new("", 0),
            order_started: Arc::default(),
            sign_stage: Arc::new(AtomicU8::new(SignStage::Search as u8)),
            game_state: Arc::new(GameState::default()),
        }
    }
}
#[allow(clippy::single_match)]
async fn handle(bot: Client, event: Event, state: State) -> eyre::Result<()> {
    match event {
        Event::Packet(packet) => match packet.as_ref() {
            ClientboundGamePacket::OpenSignEditor(sign) => {
                let stage = SignStage::from_u8(state.sign_stage.load(Ordering::SeqCst));
                info!(
                    "sign editor opened at {:?} (slot: {:?}, stage: {:?})",
                    sign.pos, sign.slot, stage
                );

                tokio::time::sleep(std::time::Duration::from_millis(250)).await;

                let (lines, description) = match stage {
                    SignStage::Search => (
                        [
                            state.order.item().to_string(),
                            "^^^^^^^^^^^^^^^".to_string(),
                            "Item suchen".to_string(),
                            String::new(),
                        ],
                        "search",
                    ),
                    SignStage::Amount => (
                        [
                            state.order.amount().to_string(),
                            String::new(),
                            String::new(),
                            String::new(),
                        ],
                        "amount",
                    ),
                    SignStage::Price => (
                        [
                            state.order.price_per_item().to_string(),
                            String::new(),
                            String::new(),
                            String::new(),
                        ],
                        "price per item",
                    ),
                    SignStage::Done => {
                        warn!("unexpected sign editor after the order flow finished");
                        return Ok(());
                    }
                };

                debug!("sign stage {:?}, lines {:?}", stage, lines);
                info!("submitting {} sign text: {:?}", description, lines[0]);
                bot.write_packet(ServerboundSignUpdate {
                    pos: sign.pos,
                    lines,
                    slot: sign.slot,
                });

                match stage {
                    SignStage::Amount => {
                        state
                            .sign_stage
                            .store(SignStage::Price as u8, Ordering::SeqCst);
                    }
                    SignStage::Price => {
                        state
                            .sign_stage
                            .store(SignStage::Done as u8, Ordering::SeqCst);
                    }
                    SignStage::Search | SignStage::Done => {}
                }
            }
            ClientboundGamePacket::OpenScreen(screen) => {
                info!(
                    "server opened menu id {} title {:?}",
                    screen.container_id, screen.title
                );
            }
            ClientboundGamePacket::ContainerClose(close) => {
                info!("server closed container id {}", close.container_id);
            }
            ClientboundGamePacket::ContainerSetContent(content) => {
                debug!(
                    "container content id {} slots {}",
                    content.container_id,
                    content.items.len()
                );
            }
            ClientboundGamePacket::SystemChat(chat) => {
                info!("chat: {}", chat.content.to_string());
            }
            _ => {
                trace!("received package {:?}", packet)
            }
        },
        Event::Disconnect(reason) => {
            warn!(
                "disconnected: {}",
                reason.map(|r| r.to_string()).unwrap_or_default()
            );
        }
        Event::ConnectionFailed(error) => {
            warn!("connection failed: {error}");
        }
        Event::Spawn => {
            info!("spawned");
            if state.order_started.swap(true, Ordering::SeqCst) {
                warn!("spawned again; order flow is already running, ignoring this spawn");
                return Ok(());
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;

            let handle =
                state.order.get_order_handle(&bot).await.ok_or_else(|| {
                    std::io::Error::other("Error in getting the inventory handle")
                })?;

            for (index, slot) in handle.contents().unwrap().iter().enumerate() {
                debug!("Checking slot {index}: {slot:?}");
                let ItemStack::Present(item) = slot else {
                    continue;
                };
                debug!("item {:#?}", item);
            }

            let handle = match click_and_wait_for_menu(&bot, &handle, 53, 40).await {
                Some(handle) => handle,
                None => {
                    warn!("could not open the buy-order menu");
                    return Ok(());
                }
            };

            info!("new menu id: {} title: {:?}", handle.id(), handle.title());

            for (index, slot) in handle.contents().unwrap().iter().enumerate() {
                debug!("Checking slot {index}: {slot:?}");
                let ItemStack::Present(item) = slot else {
                    continue;
                };
                debug!("item {:#?}", item);
            }

            // "Search" closes the chest and opens a sign editor; the sign
            // handler above fills it in, after which the server opens the
            // results menu.
            let handle = match click_and_wait_for_menu(&bot, &handle, 46, 100).await {
                Some(handle) => handle,
                None => {
                    warn!("could not open the search menu");
                    return Ok(());
                }
            };

            info!("new menu id: {} title: {:?}", handle.id(), handle.title());
            for (index, slot) in handle.contents().unwrap().iter().enumerate() {
                debug!("Checking slot {index}: {slot:?}");
                let ItemStack::Present(item) = slot else {
                    continue;
                };
                debug!("item {:#?}", item);
            }

            // Clicking the result item opens two more sign editors:
            // first the amount of items, then the price per item. The sign
            // handler above submits both automatically, after which the server
            // should open the final order confirmation menu.
            state
                .sign_stage
                .store(SignStage::Amount as u8, Ordering::SeqCst);
            info!("clicking result slot 0 to start amount/price signs");
            let handle = match click_and_wait_for_menu(&bot, &handle, 0, 100).await {
                Some(handle) => handle,
                None => {
                    warn!("could not finish the amount/price sign flow");
                    return Ok(());
                }
            };

            info!("new menu id: {} title: {:?}", handle.id(), handle.title());
            for (index, slot) in handle.contents().unwrap().iter().enumerate() {
                debug!("Checking slot {index}: {slot:?}");
                let ItemStack::Present(item) = slot else {
                    continue;
                };
                debug!("item {:#?}", item);
            }

            // The confirmation menu has `Order aufgeben` in slot 6. Clicking it
            // actually creates the order and spends the money, then the server
            // closes the menu.
            info!("clicking final confirmation slot 6");
            if click_and_wait_for_menu_close(&bot, &handle, 6, 100).await {
                info!("order confirmed; order flow complete");
            } else {
                warn!("could not confirm the order");
            }
            //let a = state.order.claim_order(&bot).await;
            if let Err(error) = state.order.sell_inventory(&bot).await {
                warn!("selling inventory failed: {error}");
            }

            info!("selling step finished");
        }
        _ => {}
    }

    Ok(())
}
