#[derive(Clone, Debug)]
pub enum Action {
    SendChatMessage(String),
    SetUpBuyOrder(String),
}
