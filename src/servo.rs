pub const PWM_PERIOD_US: u32 = 20_000;
pub const PWM_TOP: u16 = 49_999;
pub const PWM_DIVIDER: u8 = 50;
pub const SERVO_MIN_PULSE_US: u16 = 500;
pub const SERVO_MAX_PULSE_US: u16 = 2_500;
pub const SERVO_BRINGUP_MIN_PULSE_US: u16 = 1_000;
pub const SERVO_BRINGUP_MAX_PULSE_US: u16 = 2_000;
pub const NEUTRAL_SETTLE_MS: u32 = 500;
pub const SERVO_BRINGUP_MAX_HOLD_MS: u32 = 2_000;
pub const SERVO_PREFLIGHT_DELTA_US: u16 = 25;
pub const SERVO_PREFLIGHT_HOLD_MS: u32 = 120;

#[cfg(all(feature = "alarm-servo", feature = "servo-bringup"))]
compile_error!(
    "features `alarm-servo` and `servo-bringup` both claim GPIO16/PWM_SLICE0; enable only one"
);

#[cfg(all(
    target_arch = "arm",
    any(feature = "servo-bringup", feature = "alarm-servo")
))]
pub const EXPECTED_SYS_CLOCK_HZ: u32 = 125_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServoError {
    PulseOutOfRange,
    BringupPulseOutOfRange,
    BringupHoldOutOfRange,
}

pub fn pulse_us_to_compare(pulse_us: u16) -> Result<u16, ServoError> {
    if !(SERVO_MIN_PULSE_US..=SERVO_MAX_PULSE_US).contains(&pulse_us) {
        return Err(ServoError::PulseOutOfRange);
    }

    Ok(((u32::from(pulse_us) * u32::from(PWM_TOP + 1)) / PWM_PERIOD_US) as u16)
}

pub fn validate_bringup_sequence(
    neutral_pulse_us: u16,
    target_pulse_us: u16,
    hold_ms: u32,
) -> Result<(), ServoError> {
    validate_bringup_pulse(neutral_pulse_us)?;
    validate_bringup_pulse(target_pulse_us)?;

    if !(1..=SERVO_BRINGUP_MAX_HOLD_MS).contains(&hold_ms) {
        return Err(ServoError::BringupHoldOutOfRange);
    }

    Ok(())
}

fn validate_bringup_pulse(pulse_us: u16) -> Result<(), ServoError> {
    if !(SERVO_BRINGUP_MIN_PULSE_US..=SERVO_BRINGUP_MAX_PULSE_US).contains(&pulse_us) {
        return Err(ServoError::BringupPulseOutOfRange);
    }

    Ok(())
}

pub fn preflight_pulses(neutral_pulse_us: u16, delta_us: u16) -> Result<(u16, u16), ServoError> {
    let low = neutral_pulse_us
        .checked_sub(delta_us)
        .ok_or(ServoError::BringupPulseOutOfRange)?;
    let high = neutral_pulse_us
        .checked_add(delta_us)
        .ok_or(ServoError::BringupPulseOutOfRange)?;

    validate_bringup_pulse(low)?;
    validate_bringup_pulse(high)?;

    Ok((low, high))
}

#[cfg(all(
    target_arch = "arm",
    any(feature = "servo-bringup", feature = "alarm-servo")
))]
mod arm {
    use embassy_rp::Peripheral;
    use embassy_rp::clocks::clk_sys_freq;
    use embassy_rp::pac;
    use embassy_rp::peripherals::{PIN_16, PWM_SLICE0};
    use embassy_rp::pwm::{Config as PwmConfig, Pwm};
    use embassy_time::{Duration, Timer};
    use fixed::traits::ToFixed;

    use super::{
        EXPECTED_SYS_CLOCK_HZ, PWM_DIVIDER, PWM_TOP, ServoError, preflight_pulses,
        pulse_us_to_compare, validate_bringup_sequence,
    };

    pub struct Servo<'d> {
        pwm: Pwm<'d>,
    }

    impl<'d> Servo<'d> {
        pub fn new_gpio16(
            slice: impl Peripheral<P = PWM_SLICE0> + 'd,
            pin: impl Peripheral<P = PIN_16> + 'd,
            initial_pulse_us: u16,
        ) -> Self {
            let actual_hz = clk_sys_freq();
            assert_eq!(actual_hz, EXPECTED_SYS_CLOCK_HZ);
            validate_bringup_sequence(initial_pulse_us, initial_pulse_us, 1)
                .expect("servo initial pulse outside bring-up range");

            let compare =
                pulse_us_to_compare(initial_pulse_us).expect("servo initial pulse out of range");
            let mut config = PwmConfig::default();
            config.divider = PWM_DIVIDER.to_fixed();
            config.top = PWM_TOP;
            config.compare_a = compare;
            config.compare_b = 0;

            Self {
                pwm: Pwm::new_output_a(slice, pin, config),
            }
        }

        pub fn set_pulse_us(&mut self, pulse_us: u16) -> Result<(), ServoError> {
            let compare = pulse_us_to_compare(pulse_us)?;
            let mut config = PwmConfig::default();
            config.divider = PWM_DIVIDER.to_fixed();
            config.top = PWM_TOP;
            config.compare_a = compare;
            config.compare_b = 0;
            self.pwm.set_config(&config);
            Ok(())
        }

        pub async fn move_once(
            &mut self,
            neutral_pulse_us: u16,
            target_pulse_us: u16,
            hold_ms: u32,
            neutral_settle_ms: u32,
        ) {
            validate_bringup_sequence(neutral_pulse_us, target_pulse_us, hold_ms)
                .expect("servo move outside bring-up safety bounds");
            self.set_pulse_us(neutral_pulse_us)
                .expect("servo neutral pulse out of range");
            Timer::after(Duration::from_millis(u64::from(neutral_settle_ms))).await;
            self.set_pulse_us(target_pulse_us)
                .expect("servo target pulse out of range");
            Timer::after(Duration::from_millis(u64::from(hold_ms))).await;
            self.set_pulse_us(neutral_pulse_us)
                .expect("servo neutral pulse out of range");
            Timer::after(Duration::from_millis(u64::from(neutral_settle_ms))).await;
        }

        pub async fn preflight_check(
            &mut self,
            neutral_pulse_us: u16,
            delta_us: u16,
            hold_ms: u32,
            neutral_settle_ms: u32,
        ) {
            let (low_pulse_us, high_pulse_us) = preflight_pulses(neutral_pulse_us, delta_us)
                .expect("servo preflight outside safety bounds");

            self.set_pulse_us(neutral_pulse_us)
                .expect("servo neutral pulse out of range");
            Timer::after(Duration::from_millis(u64::from(neutral_settle_ms))).await;
            self.set_pulse_us(low_pulse_us)
                .expect("servo preflight low pulse out of range");
            Timer::after(Duration::from_millis(u64::from(hold_ms))).await;
            self.set_pulse_us(high_pulse_us)
                .expect("servo preflight high pulse out of range");
            Timer::after(Duration::from_millis(u64::from(hold_ms))).await;
            self.set_pulse_us(neutral_pulse_us)
                .expect("servo neutral pulse out of range");
            Timer::after(Duration::from_millis(u64::from(neutral_settle_ms))).await;
        }

        pub fn release_signal(&mut self) {
            let mut config = PwmConfig::default();
            config.divider = PWM_DIVIDER.to_fixed();
            config.top = PWM_TOP;
            config.compare_a = 0;
            config.compare_b = 0;
            self.pwm.set_config(&config);
        }

        pub fn deactivate(self) {
            drop(self.pwm);
            set_gpio16_output_low();
        }
    }

    fn set_gpio16_output_low() {
        const PIN: usize = 16;
        const BIT: u32 = 1 << PIN;

        pac::SIO.gpio_out(0).value_clr().write_value(BIT);
        pac::IO_BANK0.gpio(PIN).ctrl().write(|w| {
            w.set_funcsel(pac::io::vals::Gpio0ctrlFuncsel::SIO_0 as _);
        });
        pac::PADS_BANK0.gpio(PIN).modify(|w| {
            w.set_ie(true);
        });
        pac::SIO.gpio_oe(0).value_set().write_value(BIT);
    }
}

#[cfg(all(
    target_arch = "arm",
    any(feature = "servo-bringup", feature = "alarm-servo")
))]
pub use arm::Servo;

#[cfg(test)]
mod tests {
    use super::{
        SERVO_BRINGUP_MAX_HOLD_MS, SERVO_BRINGUP_MAX_PULSE_US, SERVO_BRINGUP_MIN_PULSE_US,
        SERVO_MAX_PULSE_US, SERVO_MIN_PULSE_US, ServoError, pulse_us_to_compare,
        validate_bringup_sequence,
    };

    #[test]
    fn compare_conversion_uses_integer_pwm_math() {
        assert_eq!(pulse_us_to_compare(1500), Ok(3750));
        assert_eq!(pulse_us_to_compare(2000), Ok(5000));
    }

    #[test]
    fn compare_conversion_rejects_pulses_outside_absolute_range() {
        assert_eq!(
            pulse_us_to_compare(SERVO_MIN_PULSE_US - 1),
            Err(ServoError::PulseOutOfRange)
        );
        assert_eq!(
            pulse_us_to_compare(SERVO_MAX_PULSE_US + 1),
            Err(ServoError::PulseOutOfRange)
        );
    }

    #[test]
    fn bringup_sequence_accepts_configured_safe_motion() {
        assert_eq!(validate_bringup_sequence(1500, 2000, 1000), Ok(()));
    }

    #[test]
    fn bringup_sequence_rejects_pulses_outside_bringup_range() {
        assert_eq!(
            validate_bringup_sequence(SERVO_BRINGUP_MIN_PULSE_US - 1, 1500, 1000),
            Err(ServoError::BringupPulseOutOfRange)
        );
        assert_eq!(
            validate_bringup_sequence(1500, SERVO_BRINGUP_MAX_PULSE_US + 1, 1000),
            Err(ServoError::BringupPulseOutOfRange)
        );
    }

    #[test]
    fn bringup_sequence_rejects_hold_outside_bringup_range() {
        assert_eq!(
            validate_bringup_sequence(1500, 2000, 0),
            Err(ServoError::BringupHoldOutOfRange)
        );
        assert_eq!(
            validate_bringup_sequence(1500, 2000, SERVO_BRINGUP_MAX_HOLD_MS + 1),
            Err(ServoError::BringupHoldOutOfRange)
        );
    }

    #[test]
    fn preflight_pulses_are_centered_around_neutral() {
        assert_eq!(super::preflight_pulses(1500, 25), Ok((1475, 1525)));
    }

    #[test]
    fn preflight_pulses_reject_out_of_range_values() {
        assert_eq!(
            super::preflight_pulses(SERVO_BRINGUP_MIN_PULSE_US, 25),
            Err(ServoError::BringupPulseOutOfRange)
        );
        assert_eq!(
            super::preflight_pulses(SERVO_BRINGUP_MAX_PULSE_US, 25),
            Err(ServoError::BringupPulseOutOfRange)
        );
    }
}
