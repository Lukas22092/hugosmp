use azalea::Client;
use tracing::{info, warn};

use crate::State;

pub trait Utilities {
    fn set_up_buy_order(&self, state: &State);
}

impl Utilities for Client {
    fn set_up_buy_order(&self, state: &State) {
        let command = "/order";
        info!(
            phase = state.phase,
            queued_tasks = state.tasks.len(),
            command,
            "Sending command to open order GUI"
        );
        self.chat(command);
        warn!(
            phase = state.phase,
            "Command sent; waiting for OpenScreen/ContainerSetContent/OpenSignEditor events to continue flow"
        );
        //await the package here = -> create a cuustom future ?
    }
}
