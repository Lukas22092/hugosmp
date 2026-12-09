#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotItem {
    pub id: String,
    pub count: u32,
    pub price: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrderFilter {
    #[default]
    NewestOrder,
    MostPaid,
    MostDelivered,
    MostMoneyPerItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuctionFilter {
    #[default]
    NewestAuction,
    OldestAuction,
    LowestPrice,
    HighestPrice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrderClaimsFilter {
    #[default]
    AllOrders, // Alle Orders
    OpenOrders,      // Offene Orders
    CompletedOrders, // Abgeschlossene Orders
    EmptiedOrders,   // Geleerte Orders
    CancelledOrders, // Stornierte Orders
}

impl OrderClaimsFilter {
    pub fn next(self) -> Self {
        match self {
            Self::AllOrders => Self::OpenOrders,
            Self::OpenOrders => Self::CompletedOrders,
            Self::CompletedOrders => Self::EmptiedOrders,
            Self::EmptiedOrders => Self::CancelledOrders,
            Self::CancelledOrders => Self::AllOrders,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuctionClaimsFilter {
    #[default]
    AllAuctions,
    ActiveAuctions,
    SoldAuctions,
    ExpiredAuctions,
}

impl AuctionClaimsFilter {
    pub fn next(self) -> Self {
        match self {
            Self::AllAuctions => Self::ActiveAuctions,
            Self::ActiveAuctions => Self::SoldAuctions,
            Self::SoldAuctions => Self::ExpiredAuctions,
            Self::ExpiredAuctions => Self::AllAuctions,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MarketState<F: Copy + Eq + Default, C: Copy + Eq + Default> {
    pub page: usize,
    pub total_pages: usize,
    pub search: String,
    pub filter: F,
    pub claims_filter: C,
    pub selected_slot: Option<usize>,
    pub slots: Vec<Option<SlotItem>>,
}

impl<F: Copy + Eq + Default, C: Copy + Eq + Default> Default for MarketState<F, C> {
    fn default() -> Self {
        Self {
            page: 0,
            total_pages: 1,
            search: String::new(),
            filter: F::default(),
            claims_filter: C::default(),
            selected_slot: None,
            slots: vec![None; 36], // 9x4 grid
        }
    }
}

#[derive(Debug, Clone)]
pub enum MarketAction<F> {
    Refresh,
    Search(String),
    PrevPage,
    NextPage,
    SetFilter(F),
    CycleClaimsFilter,
    CreateListing,
    SelectSlot(usize),
}

pub trait GuiActionHandler {
    type Filter: Copy + Eq + Default;
    type ClaimsFilter: Copy + Eq + Default;

    fn state(&self) -> &MarketState<Self::Filter, Self::ClaimsFilter>;
    fn state_mut(&mut self) -> &mut MarketState<Self::Filter, Self::ClaimsFilter>;
    fn apply(&mut self, action: MarketAction<Self::Filter>);
}

#[derive(Debug, Default)]
pub struct OrderGUI {
    pub state: MarketState<OrderFilter, OrderClaimsFilter>,
}

impl OrderGUI {
    pub fn new() -> Self {
        Self {
            state: MarketState::default(),
        }
    }
}

impl GuiActionHandler for OrderGUI {
    type Filter = OrderFilter;
    type ClaimsFilter = OrderClaimsFilter;

    fn state(&self) -> &MarketState<Self::Filter, Self::ClaimsFilter> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut MarketState<Self::Filter, Self::ClaimsFilter> {
        &mut self.state
    }

    fn apply(&mut self, action: MarketAction<Self::Filter>) {
        match action {
            MarketAction::Refresh => {
                self.state.selected_slot = None;
                // Click slot 23 / request fresh order page
            }
            MarketAction::Search(query) => {
                self.state.search = query;
                self.state.page = 0;
            }
            MarketAction::PrevPage => {
                self.state.page = self.state.page.saturating_sub(1);
            }
            MarketAction::NextPage => {
                if self.state.page + 1 < self.state.total_pages {
                    self.state.page += 1;
                }
            }
            MarketAction::SetFilter(filter) => {
                self.state.filter = filter;
                self.state.page = 0;
            }
            MarketAction::CycleClaimsFilter => {
                self.state.claims_filter = self.state.claims_filter.next();
                self.state.page = 0;
            }
            MarketAction::SelectSlot(slot) => {
                self.state.selected_slot = Some(slot);
            }
            MarketAction::CreateListing => {
                // Multi-step flow: slot 40 -> slot 23 -> sign input -> confirm
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct AuctionGUI {
    pub state: MarketState<AuctionFilter, AuctionClaimsFilter>,
}

impl AuctionGUI {
    pub fn new() -> Self {
        Self {
            state: MarketState::default(),
        }
    }
}

impl GuiActionHandler for AuctionGUI {
    type Filter = AuctionFilter;
    type ClaimsFilter = AuctionClaimsFilter;

    fn state(&self) -> &MarketState<Self::Filter, Self::ClaimsFilter> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut MarketState<Self::Filter, Self::ClaimsFilter> {
        &mut self.state
    }

    fn apply(&mut self, action: MarketAction<Self::Filter>) {
        match action {
            MarketAction::Refresh => {
                self.state.selected_slot = None;
                // Request fresh auction page
            }
            MarketAction::Search(query) => {
                self.state.search = query;
                self.state.page = 0;
            }
            MarketAction::PrevPage => {
                self.state.page = self.state.page.saturating_sub(1);
            }
            MarketAction::NextPage => {
                if self.state.page + 1 < self.state.total_pages {
                    self.state.page += 1;
                }
            }
            MarketAction::SetFilter(filter) => {
                self.state.filter = filter;
                self.state.page = 0;
            }
            MarketAction::CycleClaimsFilter => {
                self.state.claims_filter = self.state.claims_filter.next();
                self.state.page = 0;
            }
            MarketAction::SelectSlot(slot) => {
                self.state.selected_slot = Some(slot);
            }
            MarketAction::CreateListing => {
                // Open create auction flow
            }
        }
    }
}
