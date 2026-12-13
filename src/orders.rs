use azalea::ecs::error::debug;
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

use crate::State;
use crate::gui::OrderGUI;

pub trait Utilities {
    fn set_up_buy_order(&self, state : &State);
}

impl Utilities for Client {
    fn set_up_buy_order(&self, state : &State) 
    {
        self.chat("/order");
        info!("Requested Order Package");
    }
}

