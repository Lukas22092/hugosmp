use crate::{buying::BuyOrderState::{NotStarted, OrderMenuState}, types::ItemName};

#[derive(Clone, Debug)]
pub enum BuyOrderState {
    NotStarted,
    OrderMenuState, //State after typing /order
    ClickedCreateOrder,
    ClickedSearch,
    SignStateSeachItem,
    ChoosingItem, //clicking it in the GUI
    SignStateChooseAmount,
    SignStateChoosePricePerItem,
    ConfirmMenu,
    SubmittedOrder,
}

#[derive(Clone, Debug)]
pub struct BuyOrder {
    pub item: ItemName,
    pub amount: u64,
    pub price_per_item: Option<u64>,
    pub state: BuyOrderState,
}

impl BuyOrder {
    pub fn new(item: ItemName, amount: u64) -> Self {
        Self {
            item,
            amount,
            price_per_item: None,
            state: BuyOrderState::NotStarted,
        }
    }

 pub fn step(&mut self) {
        use BuyOrderState::*;

        self.state = match &self.state {
            NotStarted => OrderMenuState,
            OrderMenuState => ClickedCreateOrder,
            ClickedCreateOrder => ClickedSearch,
            ClickedSearch => SignStateSeachItem,
            SignStateSeachItem => ChoosingItem,
            ChoosingItem => SignStateChooseAmount,
            SignStateChooseAmount => SignStateChoosePricePerItem,
            SignStateChoosePricePerItem => ConfirmMenu,
            ConfirmMenu => SubmittedOrder,
            SubmittedOrder => SubmittedOrder,
        };
    }

}
