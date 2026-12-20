use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::gui::*;
use crate::handler::handle_packet;
use crate::tasks::Task;
use azalea::prelude::*;
use azalea::protocol::packets::game::{
    ClientboundGamePacket, s_sign_update::ServerboundSignUpdate,
};
use azalea::registry::item::ItemStack;
use orders::*;
use tokio::time::Duration;
use tracing::{debug, info, trace, warn};
use tracing_subscriber::{
    EnvFilter, Layer, Registry, fmt, fmt::format::FmtSpan, layer::SubscriberExt,
    util::SubscriberInitExt,
};
mod buying;
mod gui;
mod handler;
mod orders;
mod tasks;
mod types;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SignStage {
    /// Item search query, opened by the "Suche" button.
    Search = 0,
    /// Amount of items to order, opened by clicking the result item.
    Amount = 1,
    /// Price to pay per item, opened after submitting the amount.
    Price = 2,
    /// No more sign editors expected for this order.
    Done = 3,
}

struct GameState {
    is_spawned: AtomicBool,
    order_started: AtomicBool,
    sign_stage: AtomicU8,
}

impl GameState {
    fn new() -> Self {
        Self {
            is_spawned: AtomicBool::new(false),
            order_started: AtomicBool::new(false),
            sign_stage: AtomicU8::new(SignStage::Search as u8),
        }
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Component, Default)]
pub struct State {
    pub game_state: Arc<GameState>,
    pub Tasks: VecDeque<Task>,
    pub order: Order,
}

impl State {
    fn sign_stage(&self) -> SignStage {
        match self.game_state.sign_stage.load(Ordering::SeqCst) {
            0 => SignStage::Search,
            1 => SignStage::Amount,
            2 => SignStage::Price,
            _ => SignStage::Done,
        }
    }
}

fn make_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(
            "info,mc=debug,azalea_client=info,azalea=warn,azalea_core=warn,azalea_entity=warn,azalea_protocol=warn,azalea_client::plugins::packet::game::events=debug",
        )
    })
}

#[tokio::main]
async fn main() -> AppExit {
    fs::create_dir_all("logs").expect("failed to create logs directory");

    let log_file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open("logs/bot.log")
        .expect("failed to open logs/bot.log");

    let (non_blocking, _guard) = tracing_appender::non_blocking(log_file);

    let stdout_layer = fmt::layer()
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .with_span_events(FmtSpan::NEW | FmtSpan::CLOSE)
        .with_filter(make_filter());

    let file_layer = fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .with_span_events(FmtSpan::NEW | FmtSpan::CLOSE)
        .with_writer(non_blocking)
        .with_filter(make_filter());

    Registry::default()
        .with(stdout_layer)
        .with(file_layer)
        .init();

    info!(
        version = env!("CARGO_PKG_VERSION"),
        log_file = "logs/bot.log",
        "Starting mc bot"
    );

    info!("Authenticating Microsoft account...");
    let account = Account::microsoft("beispielacc1@gmx.de")
        .await
        .expect("Microsoft auth failed");
    info!(username = %account.username(), "Authenticated account");

    let mut initial_state = State {
        Tasks: VecDeque::new(),
        game_state: Arc::new(GameState::new()),
        order: Order::new("packed ice", 100).with_price_per_item(41),
    };

    initial_state
        .Tasks
        .push_back(Task::SetUpBuyOrder(initial_state.order.item().to_string()));

    let server = "hugosmp.net";
    info!(server, "Connecting to server");
    let exit = ClientBuilder::new()
        .set_handler(handle)
        .set_state(initial_state)
        .start(account, server)
        .await;

    warn!(?exit, "Client exited");
    exit
}

#[allow(clippy::single_match)]
async fn handle(bot: Client, event: Event, mut state: State) -> eyre::Result<()> {
    match event {
        Event::Init => {
            info!("Client initialized");
        }
        Event::Login => {
            info!("Logged in to server, waiting for spawn...");
        }
        Event::Spawn => {
            if state.game_state.is_spawned.swap(true, Ordering::SeqCst) {
                debug!("Spawn already handled; skipping startup flow");
                return Ok(());
            }
            info!("Successfully spawned");

            // The server sends its final login `ContainerClose` around the same
            // time the first GUI opens. Let login packets settle first.
            tokio::time::sleep(Duration::from_secs(2)).await;

            if state.game_state.order_started.swap(true, Ordering::SeqCst) {
                warn!("order flow already started; ignoring this spawn");
                return Ok(());
            }

            // --- Stage 1: open the order GUI with the item in the command ---
            let handle = match state.order.get_order_handle(&bot).await {
                Some(handle) => handle,
                None => {
                    warn!("could not open the order GUI");
                    return Ok(());
                }
            };
            log_container(&handle, "order GUI");

            // --- Stage 2: "Order erstellen" (slot 53) opens the item picker ---
            let handle = match click_and_wait_for_menu(&bot, &handle, 53, 40).await {
                Some(handle) => handle,
                None => {
                    warn!("could not open the buy-order menu");
                    return Ok(());
                }
            };
            log_container(&handle, "item selection menu");

            // --- Stage 3: "Suche" (slot 46) opens the search sign ---
            // Clicking an item slot here would directly select that item
            // (slot 6 is wooden slabs); "Suche" is the correct button.
            let handle = match click_and_wait_for_menu(&bot, &handle, 46, 100).await {
                Some(handle) => handle,
                None => {
                    warn!("could not open the search results menu");
                    return Ok(());
                }
            };
            log_container(&handle, "search results menu");

            // --- Stage 4: click the first result (slot 0) -> amount/price signs ---
            state
                .game_state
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
            log_container(&handle, "confirmation menu");

            // --- Stage 5: "Order aufgeben" (slot 6) places the order ---
            info!("clicking final confirmation slot 6");
            if click_and_wait_for_menu_close(&bot, &handle, 6, 100).await {
                info!("order confirmed; order flow complete");
            } else {
                warn!("could not confirm the order");
            }
        }
        Event::Disconnect(reason) => {
            warn!(?reason, "Disconnected from server");
            state.game_state.is_spawned.store(false, Ordering::SeqCst);
        }
        Event::Chat(m) => {
            let message = m.message().to_string();
            if message.contains("Order erstellt") {
                info!(%message, "Order creation confirmed by server");
            } else {
                trace!(message, "Chat message received");
            }
        }
        Event::Tick => {
            // Keep tick silent to avoid log spam.
        }

        Event::Packet(packet) => match packet.as_ref() {
            ClientboundGamePacket::OpenSignEditor(sign) => {
                let stage = state.sign_stage();
                info!(
                    ?stage,
                    pos = ?sign.pos,
                    slot = ?sign.slot,
                    "Sign editor opened"
                );

                // The server needs a moment to finish opening the editor
                // before it accepts the text update.
                tokio::time::sleep(Duration::from_millis(250)).await;

                let lines: [String; 4] = match stage {
                    SignStage::Search => [
                        state.order.item().to_string(),
                        "^^^^^^^^^^^^^^^".to_string(),
                        "Item suchen".to_string(),
                        String::new(),
                    ],
                    SignStage::Amount => [
                        state.order.amount().to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    SignStage::Price => [
                        state.order.price_per_item().to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    SignStage::Done => {
                        warn!("unexpected sign editor after the order flow finished");
                        return Ok(());
                    }
                };

                debug!(?stage, ?lines, "submitting sign text");
                bot.write_packet(ServerboundSignUpdate {
                    pos: sign.pos,
                    lines,
                    slot: sign.slot,
                });

                match stage {
                    SignStage::Amount => state
                        .game_state
                        .sign_stage
                        .store(SignStage::Price as u8, Ordering::SeqCst),
                    SignStage::Price => state
                        .game_state
                        .sign_stage
                        .store(SignStage::Done as u8, Ordering::SeqCst),
                    SignStage::Search | SignStage::Done => {}
                }
            }
            ClientboundGamePacket::ContainerSetContent(content) => {
                // Detailed slot dump for diagnosing GUI layouts.
                handle_packet(content);
            }
            other => {
                trace!(packet = ?other, "Received unhandled game packet");
            }
        },
        other => {
            trace!(event = ?other, "Received unhandled event");
        }
    }

    Ok(())
}

fn log_container(handle: &azalea::container::ContainerHandleRef, label: &str) {
    info!(
        container_id = handle.id(),
        title = ?handle.title(),
        "new menu: {label}"
    );
    if let Some(contents) = handle.contents() {
        for (index, slot) in contents.iter().enumerate() {
            let ItemStack::Present(item) = slot else {
                continue;
            };
            debug!(slot = index, kind = ?item.kind, count = item.count, "menu item");
        }
    }
}
