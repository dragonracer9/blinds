use crate::config::CONFIG;
use crate::status_led::BlinkPattern;
use crate::{ntp, time_sync};
use cyw43::{JoinAuth, JoinOptions};
use cyw43_pio::{DEFAULT_CLOCK_DIVIDER, PioSpi};
use defmt::{Debug2Format, info, warn};
use embassy_executor::Spawner;
use embassy_net::{Config, StackResources};
use embassy_rp::bind_interrupts;
use embassy_rp::gpio::{Level, Output};
use embassy_rp::peripherals::{DMA_CH0, PIN_23, PIN_24, PIN_25, PIN_29, PIO0};
use embassy_rp::pio::{InterruptHandler, Pio};
use embassy_time::{Duration, Timer, with_timeout};
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => InterruptHandler<PIO0>;
});

include!(concat!(env!("OUT_DIR"), "/wifi_credentials.rs"));

const JOIN_RETRY_DELAY: Duration = Duration::from_secs(5);
const DHCP_CONFIG_TIMEOUT: Duration = Duration::from_secs(30);
const STATUS_LED_GPIO: u8 = 0;
const STATUS_LED_BLINK_MS: u64 = 120;

static WIFI_STATE: StaticCell<cyw43::State> = StaticCell::new();
static NET_RESOURCES: StaticCell<StackResources<4>> = StaticCell::new();

#[repr(C, align(4))]
struct AlignedBytes<const N: usize>([u8; N]);

macro_rules! include_aligned_bytes {
    ($path:literal) => {{
        static BYTES: AlignedBytes<{ include_bytes!($path).len() }> =
            AlignedBytes(*include_bytes!($path));
        &BYTES.0
    }};
}

pub struct WifiPeripherals {
    pub pio0: PIO0,
    pub dma_ch0: DMA_CH0,
    pub pin_23: PIN_23,
    pub pin_24: PIN_24,
    pub pin_25: PIN_25,
    pub pin_29: PIN_29,
}

#[embassy_executor::task]
pub async fn run(spawner: Spawner, peripherals: WifiPeripherals) -> ! {
    info!("wifi init");

    let fw = include_aligned_bytes!("../firmware/cyw43/43439A0.bin");
    let clm = include_aligned_bytes!("../firmware/cyw43/43439A0_clm.bin");

    let pwr = Output::new(peripherals.pin_23, Level::Low);
    let cs = Output::new(peripherals.pin_25, Level::High);

    let mut pio = Pio::new(peripherals.pio0, Irqs);
    let spi = PioSpi::new(
        &mut pio.common,
        pio.sm0,
        DEFAULT_CLOCK_DIVIDER,
        pio.irq0,
        cs,
        peripherals.pin_24,
        peripherals.pin_29,
        peripherals.dma_ch0,
    );

    let state = WIFI_STATE.init(cyw43::State::new());
    let (net_device, mut control, runner) = cyw43::new(state, pwr, spi, fw).await;
    spawner.spawn(cyw43_task(runner)).unwrap();

    control.init(clm).await;
    control
        .set_power_management(cyw43::PowerManagementMode::PowerSave)
        .await;

    let mac = control.address().await;
    let net_seed = seed_from_mac(mac);
    let config = Config::dhcpv4(Default::default());
    let (stack, runner) = embassy_net::new(
        net_device,
        config,
        NET_RESOURCES.init(StackResources::new()),
        net_seed,
    );
    spawner.spawn(net_task(runner)).unwrap();

    loop {
        loop {
            info!("wifi joining");
            let mut options = JoinOptions::new(WIFI_PASSWORD.as_bytes());
            options.auth = JoinAuth::Wpa2;

            match control.join(WIFI_SSID, options).await {
                Ok(()) => break,
                Err(err) => {
                    warn!("wifi join failed status={=u32}", err.status);
                    Timer::after(JOIN_RETRY_DELAY).await;
                }
            }
        }

        info!("wifi waiting link");
        stack.wait_link_up().await;
        info!("wifi link up");

        info!("wifi waiting dhcp");
        match with_timeout(DHCP_CONFIG_TIMEOUT, stack.wait_config_up()).await {
            Ok(()) => break,
            Err(_) => {
                warn!(
                    "wifi dhcp timed out link_up={:?}; rejoining",
                    stack.is_link_up()
                );
                control.leave().await;
                Timer::after(JOIN_RETRY_DELAY).await;
            }
        }
    }

    if let Some(config) = stack.config_v4() {
        info!(
            "wifi connected ip={:?} gateway={:?}",
            Debug2Format(&config.address),
            Debug2Format(&config.gateway)
        );
    } else {
        info!("wifi connected");
    }
    blink_status_led(&mut control, BlinkPattern::WifiConnected).await;

    let mut first_ntp_sync_pending = true;
    loop {
        match ntp::sync_with_fallback(stack, CONFIG.ntp.servers).await {
            Ok(utc) => {
                info!(
                    "ntp synced utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                    utc.date.year,
                    utc.date.month,
                    utc.date.day,
                    utc.time.hour,
                    utc.time.minute,
                    utc.time.second
                );
                time_sync::signal_ntp_utc(utc);
                if first_ntp_sync_pending {
                    blink_status_led(&mut control, BlinkPattern::FirstNtpSync).await;
                    first_ntp_sync_pending = false;
                }
                Timer::after(Duration::from_secs(CONFIG.ntp.sync_interval_secs)).await;
            }
            Err(error) => {
                warn!("ntp sync failed: {:?}", error);
                Timer::after(Duration::from_secs(CONFIG.ntp.retry_interval_secs)).await;
            }
        }
    }
}

#[embassy_executor::task]
async fn cyw43_task(
    runner: cyw43::Runner<'static, Output<'static>, PioSpi<'static, PIO0, 0, DMA_CH0>>,
) -> ! {
    runner.run().await
}

#[embassy_executor::task]
async fn net_task(mut runner: embassy_net::Runner<'static, cyw43::NetDriver<'static>>) -> ! {
    runner.run().await
}

async fn blink_status_led(control: &mut cyw43::Control<'_>, pattern: BlinkPattern) {
    for _ in 0..pattern.blink_count() {
        control.gpio_set(STATUS_LED_GPIO, true).await;
        Timer::after_millis(STATUS_LED_BLINK_MS).await;
        control.gpio_set(STATUS_LED_GPIO, false).await;
        Timer::after_millis(STATUS_LED_BLINK_MS).await;
    }
}

fn seed_from_mac(mac: [u8; 6]) -> u64 {
    let mut seed = 0x4359_5734_335f_4d41u64;
    for byte in mac {
        seed = seed.rotate_left(8) ^ u64::from(byte);
    }
    seed
}
