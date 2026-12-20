use crate::{buying::BuyOrder, types::ItemName};

#[derive(Clone, Debug)]
pub enum Task {
    SetUpBuyOrder(BuyOrder),
    NoTask,
}
