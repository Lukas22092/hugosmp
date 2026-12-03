pub enum MarketAction {
    Refresh,
    Search(String),
    PrevPage,
    NextPage,
    OpenFilter(FilterType),
    YourClaimings(ClaimsFilter),
    CreateListing,
    SelectSlot(usize),
}

pub enum ClaimsFilter {
    OrderClaims(OrderClaimsFilter),
    AuctionClaims(AuctionClaimsFilter),
}

pub enum OrderClaimsFilter {
    AllOrders,        // Alle Orders
    OpenOrders,       // Offene Orders
    CompletedOrders,  // Abgeschlossene Orders
    EmptiedOrders,    // Geleerte Orders
    CancelledOrders,  // Stornierte Orders
}

pub enum AuctionClaimsFilter {
    AllAuctions,
    ActiveAuctions,
    SoldAuctions,
    ExpiredAuctions,
}
pub enum FilterType
{
    OrderFilter(OrderFilter),
    AuctionFilter(AuctionFilter)
}
pub enum OrderFilter
{
    NewestOrder,
    MostPaid,
    MostDelivered,
    MostMoneyPerItem


}

pub enum AuctionFilter
{
    NewestAuction,
    OldestAuction,
    LowestPrice,
    HighestPrice,
}





