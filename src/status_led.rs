#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlinkPattern {
    WifiConnected,
    NtpSync,
}

impl BlinkPattern {
    pub const fn blink_count(self) -> u8 {
        match self {
            Self::WifiConnected => 2,
            Self::NtpSync => 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BlinkPattern;

    #[test]
    fn wifi_connected_uses_double_blink() {
        assert_eq!(BlinkPattern::WifiConnected.blink_count(), 2);
    }

    #[test]
    fn ntp_sync_uses_triple_blink() {
        assert_eq!(BlinkPattern::NtpSync.blink_count(), 3);
    }
}
