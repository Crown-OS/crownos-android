//! Why a notification left the screen, numbered as in the freedesktop
//! notification spec. crownotify sends the same numbers.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    Expired,
    /// The user swiped the card away. crownotify keeps it in the
    /// notification center, where an update to its id still shows.
    Dismissed,
    /// The sender closed it.
    ClosedByCall,
    Undefined,
}

impl CloseReason {
    pub fn from_wire(code: u32) -> Self {
        match code {
            1 => Self::Expired,
            2 => Self::Dismissed,
            3 => Self::ClosedByCall,
            _ => Self::Undefined,
        }
    }

    /// Whether the card is gone, so the next update must post a new one.
    pub fn ends_card(self) -> bool {
        matches!(self, Self::Expired | Self::ClosedByCall)
    }
}

#[cfg(test)]
mod tests {
    use super::CloseReason;

    #[test]
    fn a_dismissed_card_lives_on_in_the_notification_center() {
        assert!(!CloseReason::from_wire(2).ends_card());
        assert!(CloseReason::from_wire(1).ends_card());
        assert!(CloseReason::from_wire(3).ends_card());
        assert!(!CloseReason::from_wire(4).ends_card());
    }
}
