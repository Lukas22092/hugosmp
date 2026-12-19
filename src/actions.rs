




#[derive(Clone)]
pub enum Action
{
    SendChatMessage(String),
    SetUpBuyOrder(String),
}