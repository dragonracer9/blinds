use crate::clock::DateTime;
use crate::timezone::LocalTimePolicy;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirmwareConfig<const ALARM_COUNT: usize> {
    pub alarms: [AlarmConfig; ALARM_COUNT],
    pub rtc: RtcConfig,
    pub servo: ServoConfig,
    pub wifi: WifiConfig,
    pub ntp: NtpConfig,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlarmConfig {
    pub hour: u8,
    pub minute: u8,
    pub local_time_policy: LocalTimePolicy,
    pub target_pulse_us: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RtcConfig {
    pub debug_status_log_interval_secs: u64,
    pub release_status_log_interval_secs: u64,
}

impl RtcConfig {
    pub const fn status_log_interval_secs(&self) -> u64 {
        if cfg!(debug_assertions) {
            self.debug_status_log_interval_secs
        } else {
            self.release_status_log_interval_secs
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServoConfig {
    pub gpio_pin: u8,
    pub neutral_pulse_us: u16,
    pub movement_duration_ms: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WifiConfig {
    pub credentials_source: CredentialsSource,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialsSource {
    NotConfigured,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NtpConfig {
    pub servers: &'static [&'static str],
    pub sync_interval_secs: u64,
    pub retry_interval_secs: u64,
}

pub const CONFIG: FirmwareConfig<4> = FirmwareConfig {
    alarms: [
        AlarmConfig {
            hour: 6,
            minute: 0,
            local_time_policy: LocalTimePolicy::EuropeBerlin,
            target_pulse_us: 1700,
        },
        AlarmConfig {
            hour: 7,
            minute: 30,
            local_time_policy: LocalTimePolicy::EuropeBerlin,
            target_pulse_us: 1300,
        },
        AlarmConfig {
            hour: 18,
            minute: 0,
            local_time_policy: LocalTimePolicy::EuropeBerlin,
            target_pulse_us: 1700,
        },
        AlarmConfig {
            hour: 22,
            minute: 0,
            local_time_policy: LocalTimePolicy::EuropeBerlin,
            target_pulse_us: 1300,
        },
    ],
    rtc: RtcConfig {
        debug_status_log_interval_secs: 1,
        release_status_log_interval_secs: 30,
    },
    servo: ServoConfig {
        gpio_pin: 16,
        neutral_pulse_us: 1500,
        movement_duration_ms: 500,
    },
    wifi: WifiConfig {
        credentials_source: CredentialsSource::NotConfigured,
    },
    ntp: NtpConfig {
        servers: &["pool.ntp.org", "time.google.com", "time.cloudflare.com"],
        sync_interval_secs: 24 * 60 * 60,
        retry_interval_secs: 15 * 60,
    },
};

pub fn initial_rtc_seed() -> DateTime {
    if cfg!(feature = "alarm-servo-test-fire") {
        DateTime::new(2026, 5, 10, 3, 59, 50).unwrap()
    } else {
        DateTime::new(2026, 5, 10, 5, 59, 50).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use crate::clock::DateTime;
    use crate::servo::{
        PWM_PERIOD_US, SERVO_BRINGUP_MAX_HOLD_MS, SERVO_BRINGUP_MAX_PULSE_US,
        SERVO_BRINGUP_MIN_PULSE_US, SERVO_PREFLIGHT_DELTA_US, preflight_pulses,
    };
    use crate::timezone::LocalTimePolicy;

    use super::{CONFIG, CredentialsSource, FirmwareConfig};

    fn config() -> FirmwareConfig<4> {
        CONFIG
    }

    #[cfg(not(feature = "alarm-servo-test-fire"))]
    #[test]
    fn initial_rtc_seed_uses_normal_bringup_seed() {
        assert_eq!(
            super::initial_rtc_seed(),
            DateTime::new(2026, 5, 10, 5, 59, 50).unwrap()
        );
    }

    #[cfg(feature = "alarm-servo-test-fire")]
    #[test]
    fn initial_rtc_seed_forces_alarm_fire_soon() {
        assert_eq!(
            super::initial_rtc_seed(),
            DateTime::new(2026, 5, 10, 3, 59, 50).unwrap()
        );
    }

    #[test]
    fn alarm_configs_are_valid() {
        let config = config();

        assert!(!config.alarms.is_empty());
        for alarm in config.alarms {
            assert!(alarm.hour < 24);
            assert!(alarm.minute < 60);
            assert_eq!(alarm.local_time_policy, LocalTimePolicy::EuropeBerlin);
            assert!(
                (SERVO_BRINGUP_MIN_PULSE_US..=SERVO_BRINGUP_MAX_PULSE_US)
                    .contains(&alarm.target_pulse_us)
            );
            assert!(u32::from(alarm.target_pulse_us) < PWM_PERIOD_US);
        }
    }

    #[test]
    fn second_alarm_target_is_symmetric_opposite_first_alarm_around_neutral() {
        let config = config();
        let first_target = config.alarms[0].target_pulse_us;
        let second_target = config.alarms[1].target_pulse_us;
        let neutral = config.servo.neutral_pulse_us;

        assert_eq!(config.alarms[1].hour, 7);
        assert_eq!(config.alarms[1].minute, 30);
        assert_eq!(first_target - neutral, neutral - second_target);
    }

    #[test]
    fn evening_alarms_match_morning_direction_groups() {
        let config = config();

        assert_eq!((config.alarms[2].hour, config.alarms[2].minute), (18, 0));
        assert_eq!(
            config.alarms[2].target_pulse_us,
            config.alarms[0].target_pulse_us
        );
        assert_eq!((config.alarms[3].hour, config.alarms[3].minute), (22, 0));
        assert_eq!(
            config.alarms[3].target_pulse_us,
            config.alarms[1].target_pulse_us
        );
    }

    #[test]
    fn rtc_status_intervals_are_nonzero() {
        let config = config();

        assert!(config.rtc.debug_status_log_interval_secs > 0);
        assert!(config.rtc.release_status_log_interval_secs > 0);
        assert!(config.rtc.status_log_interval_secs() > 0);
    }

    #[test]
    fn servo_config_is_valid() {
        let config = config();

        assert_eq!(config.servo.gpio_pin, 16);
        assert!(
            (SERVO_BRINGUP_MIN_PULSE_US..=SERVO_BRINGUP_MAX_PULSE_US)
                .contains(&config.servo.neutral_pulse_us)
        );
        assert!(u32::from(config.servo.neutral_pulse_us) < PWM_PERIOD_US);
        assert!((1..=SERVO_BRINGUP_MAX_HOLD_MS).contains(&config.servo.movement_duration_ms));
        assert!(preflight_pulses(config.servo.neutral_pulse_us, SERVO_PREFLIGHT_DELTA_US).is_ok());
    }

    #[test]
    fn wifi_credentials_are_explicitly_unconfigured() {
        let config = config();

        assert_eq!(
            config.wifi.credentials_source,
            CredentialsSource::NotConfigured
        );
    }

    #[test]
    fn ntp_config_is_valid() {
        let config = config();

        assert!(!config.ntp.servers.is_empty());
        assert!(config.ntp.servers.iter().all(|server| !server.is_empty()));
        assert!(config.ntp.sync_interval_secs > 0);
        assert!(config.ntp.retry_interval_secs > 0);
    }
}
