use std::collections::VecDeque;
use std::sync::Arc;

use azalea::container::ContainerHandleRef;
use azalea::inventory::operations::PickupClick;
use azalea::prelude::*;
use azalea::protocol::packets::game::{
    ClientboundGamePacket, s_sign_update::ServerboundSignUpdate,
};
use azalea::registry::item::ItemStack;
use orders::*;
use tokio::sync::Mutex;
use tracing::{debug, info, trace, warn};
use tracing_subscriber::{
    EnvFilter, Layer, Registry, fmt, fmt::format::FmtSpan, layer::SubscriberExt,
    util::SubscriberInitExt,
};


use crate::actions::Action;
use crate::gui::*;
use crate::handler::handle_packet;
use tokio::time::Duration;




mod actions;
mod gui;
mod handler;
mod orders;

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

#[derive(Clone, Component, Default)]
pub struct State {
    pub game_state: Arc<GameState>,
    pub tasks : VecDeque<Action>, 
}


use std::fs::{self, OpenOptions};
fn make_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(
            "info,mc=debug,azalea=warn,azalea_core=warn,azalea_entity=warn,azalea_protocol=warn,azalea_client::plugins::packet::game::events=trace",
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
        .with_span_events(FmtSpan::ENTER | FmtSpan::EXIT)
        .with_filter(make_filter());

    let file_layer = fmt::layer()
        .with_ansi(false)
        .with_span_events(FmtSpan::ENTER | FmtSpan::EXIT)
        .with_writer(non_blocking)
        .with_filter(make_filter());

    Registry::default()
        .with(stdout_layer)
        .with(file_layer)
        .init();

    let account = Account::microsoft("beispielacc1@gmx.de").await.unwrap();
    info!("Logged in with Account {}", account.username());

    let mut initial_state = State {
        tasks : VecDeque::new(),
        game_state: Arc::new(GameState::new()),
    };

    initial_state.tasks.push_back(Action::SetUpBuyOrder("packed ice".to_string()));








    ClientBuilder::new()
        .set_handler(handle)
        .set_state(initial_state)
        .start(account, "hugosmp.net") //"127.0.0.1:25565" "hugosmp.net"
        .await
}

#[allow(clippy::single_match)]
async fn handle(bot: Client, event: Event, state: State) -> eyre::Result<()> {
    match event {
        Event::Spawn => {
            info!("Successfully spawned");
            tokio::time::sleep(Duration::from_secs(1)).await;
            bot.set_up_buy_order(&state);
            info!("order completed");
        }

        Event::Packet(packet) => match packet.as_ref() {
            ClientboundGamePacket::OpenSignEditor(sign) => {
                info!("got sign editor at {:?}", sign.pos);
                bot.write_packet(ServerboundSignUpdate {
                    pos: sign.pos,
                    lines: [
                        "packed ice".to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    slot: sign.slot,
                });
            }
            ClientboundGamePacket::ContainerClose(_close) => {}
            ClientboundGamePacket::ContainerSetSlot(slot) =>
            {
                info!("received ContainerSetSlot {:?}", slot);
            }
            ClientboundGamePacket::OpenScreen(slot) =>
            {
                info!("received OpenScreen {:?}", slot);
            }
            ClientboundGamePacket::ContainerSetContent(_content) => {
                handle_packet(_content);
                let handle = ContainerHandleRef::new(_content.container_id, bot);
                info!("container contents: {:?}",handle.contents());
                let order_erstellen_slot : u16 = 53; 
                handle.click(PickupClick::Left { slot: Some(order_erstellen_slot) });
                info!("clicked the create slot");
                let suche_slot : u16 = 46; 
                handle.click(PickupClick::Left { slot: Some(suche_slot) });
                tokio::time::sleep(Duration::from_secs(1)).await;
                 info!("clicked the suche slot");

            }
            _ => {
                trace!("received unknown package {:?}", packet);
            }
        },
        _ => 
        {
            trace!("got packet {:?}", event)

        }
    }

    Ok(())
}