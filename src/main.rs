use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::actions::Action;
use crate::gui::*;
use crate::handler::handle_packet;
use azalea::container::ContainerHandleRef;
use azalea::inventory::operations::PickupClick;
use azalea::prelude::*;
use azalea::protocol::packets::game::{
    ClientboundGamePacket, s_sign_update::ServerboundSignUpdate,
};
use azalea::registry::item::ItemStack;
use orders::*;
use tokio::sync::{Mutex, oneshot};
use tokio::time::Duration;
use tracing::{debug, info, trace, warn};
use tracing_subscriber::{
    EnvFilter, Layer, Registry, fmt, fmt::format::FmtSpan, layer::SubscriberExt,
    util::SubscriberInitExt,
};

mod actions;
mod gui;
mod handler;
mod orders;
use std::sync::atomic::Ordering::{self, Relaxed};
#[derive(Default)]
struct GameState {
    order_gui: OrderGUI,
    auction_gui: AuctionGUI,
    is_spawned: AtomicBool,
    pending_screen: Mutex<Option<oneshot::Sender<u8>>>,
}

impl GameState {
    pub fn new() -> Self {
        Self {
            order_gui: OrderGUI::new(),
            auction_gui: AuctionGUI::new(),
            is_spawned: AtomicBool::new(false),
            pending_screen: Mutex::new(None),
        }
    }
}

#[derive(Clone, Component, Default)]
pub struct State {
    pub game_state: Arc<GameState>,
    pub tasks: VecDeque<Action>,
    pub phase: u16,
}

fn make_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        // Keep our own crate verbose; keep Azalea mostly quiet except useful client/packet signals.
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

    let env_filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "(default filter)".to_string());
    info!(
        version = env!("CARGO_PKG_VERSION"),
        log_file = "logs/bot.log",
        rust_log = %env_filter,
        "Starting mc bot"
    );

    info!("Authenticating Microsoft account...");
    let account = Account::microsoft("beispielacc1@gmx.de")
        .await
        .expect("Microsoft auth failed");
    info!(username = %account.username(), "Authenticated account");

    let phase = 1;
    let mut initial_state = State {
        tasks: VecDeque::new(),
        game_state: Arc::new(GameState::new()),
        phase,
    };

    let initial_task = Action::SetUpBuyOrder("packed ice".to_string());
    info!(
        ?initial_task,
        phase = initial_state.phase,
        "Queueing initial task"
    );
    initial_state.tasks.push_back(initial_task);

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
            debug!(
                "is_spawned has the value {:.?}",
                state.game_state.is_spawned
            );
            if state.game_state.is_spawned.swap(true, Relaxed) {
                debug!("Spawn already handled; skipping startup flow");
                return Ok(());
            }
            info!(phase = state.phase, "Successfully spawned");
            state.game_state.is_spawned.store(true, Relaxed);
            let (tx, rx) = oneshot::channel::<u8>();
            *state.game_state.pending_screen.lock().await = Some(tx);
            info!(phase = state.phase, "Starting buy-order setup flow");

            bot.set_up_buy_order(&state);

            tokio::spawn(async move {
                match tokio::time::timeout(Duration::from_secs(5), rx).await {
                    Ok(Ok(container_id)) => info!(container_id, "Order GUI opened"),
                    _ => warn!("Timed out waiting for OpenScreen"),
                }
            });

            info!(
                phase = state.phase,
                "set_up_buy_order() returned (chat command sent)"
            );
        }
        Event::Disconnect(reason) => {
            warn!(?reason, "Disconnected from server");
            state.game_state.is_spawned.store(false, Relaxed);
        }
        Event::Chat(m) => {
            info!(message = m.message().to_string(), "Chat message received");
        }
        Event::Tick => {
            // Keep tick silent to avoid log spam.
        }

        Event::Packet(packet) => match packet.as_ref() {
            ClientboundGamePacket::OpenSignEditor(sign) => {
                info!("OpenSignEditor opened");

                let lines = match state.phase {
                    1 => [
                        "packed ice".to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    2 => [
                        "10".to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    3 => [
                        "10".to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    _ => {
                        warn!(
                            phase = state.phase,
                            pos = ?sign.pos,
                            slot = ?sign.slot,
                            "Received sign editor in unexpected phase; leaving sign empty"
                        );
                        [String::new(), String::new(), String::new(), String::new()]
                    }
                };

                info!(
                    phase = state.phase,
                    pos = ?sign.pos,
                    slot = ?sign.slot,
                    ?lines,
                    "Received OpenSignEditor; sending sign update"
                );

                bot.write_packet(ServerboundSignUpdate {
                    pos: sign.pos,
                    lines,
                    slot: sign.slot,
                });

                if (1..=3).contains(&state.phase) {
                    state.phase += 1;
                    info!(next_phase = state.phase, "Advanced sign-input phase");
                }
            }
            ClientboundGamePacket::ContainerClose(close) => {
                info!(container_id = close.container_id, "Container closed");
            }
            ClientboundGamePacket::ContainerSetSlot(slot) => {
                debug!(
                    container_id = slot.container_id,
                    state_id = slot.state_id,
                    slot = slot.slot,
                    item = ?slot.item_stack,
                    "Received ContainerSetSlot"
                );
            }
            ClientboundGamePacket::OpenScreen(screen) => {
                info!(
                    container_id = screen.container_id,
                    menu_type = ?screen.menu_type,
                    title = %screen.title,
                    "Received OpenScreen"
                );
                if let Some(tx) = state.game_state.pending_screen.lock().await.take() {
                    let _ = tx.send(screen.container_id as u8);
                }
            }
            ClientboundGamePacket::ContainerSetContent(content) => {
                info!(
                    container_id = content.container_id,
                    state_id = content.state_id,
                    item_count = content.items.len(),
                    carried_item = ?content.carried_item,
                    "Received ContainerSetContent"
                );
                info!("HANDLE CONTENT IS THERE");
                //handle_packet(content);
                let container = ContainerHandleRef::new(content.container_id, bot.clone());
                let contents = container.contents();
                let filled_slots = contents
                    .as_ref()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|i| !matches!(i, ItemStack::Empty))
                            .count()
                    })
                    .unwrap_or(0);
                info!(
                    container_id = content.container_id,
                    has_contents = contents.is_some(),
                    filled_slots,
                    "Container contents snapshot before clicks"
                );
                debug!(
                    container_id = content.container_id,
                    ?contents,
                    "Full container contents"
                );

                let order_erstellen_slot: u16 = 44;
                info!(
                    container_id = content.container_id,
                    slot = order_erstellen_slot,
                    "Clicking 'Order erstellen' slot"
                );
                container.click(PickupClick::Left {
                    slot: Some(order_erstellen_slot),
                });
                info!("Container Contents {:.?}",container.contents());

                let suche_slot: u16 = 53;
                info!(
                    container_id = content.container_id,
                    slot = suche_slot,
                    "Clicking 'Suche' slot"
                );
                container.click(PickupClick::Left {
                    slot: Some(suche_slot),
                });
                info!("Container Contents2 {:.?}",container.contents());

                tokio::time::sleep(Duration::from_secs(1)).await;
                let contents_after_search = container.contents();
                info!(
                    container_id = content.container_id,
                    has_contents = contents_after_search.is_some(),
                    "Container contents after search click + 1s wait"
                );
                debug!(container_id = content.container_id, contents = ?contents_after_search, "Full contents after search");

                let packed_ice_slot: u16 = 0;
                info!(
                    container_id = content.container_id,
                    slot = packed_ice_slot,
                    "Clicking item-selection slot (expected packed ice)"
                );
                container.click(PickupClick::Left {
                    slot: Some(packed_ice_slot),
                });
                tokio::time::sleep(Duration::from_secs(1)).await;
                let contents_after_item = container.contents();
                info!(
                    container_id = content.container_id,
                    has_contents = contents_after_item.is_some(),
                    "Container contents after item click + 1s wait"
                );
                debug!(container_id = content.container_id, contents = ?contents_after_item, "Full contents after item click");

                let confirm_slot: u16 = 6;
                info!(
                    container_id = content.container_id,
                    slot = confirm_slot,
                    "Clicking confirm/order-submit slot"
                );
                container.click(PickupClick::Left {
                    slot: Some(confirm_slot),
                });
                tokio::time::sleep(Duration::from_secs(1)).await;
                let contents_after_confirm = container.contents();
                info!(
                    container_id = content.container_id,
                    has_contents = contents_after_confirm.is_some(),
                    "Container contents after confirm click + 1s wait"
                );
                debug!(container_id = content.container_id, contents = ?contents_after_confirm, "Full contents after confirm");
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
