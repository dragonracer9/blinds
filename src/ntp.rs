use crate::clock::{Date, DateTime, Time};

pub const NTP_PACKET_LEN: usize = 48;
pub const NTP_TIMESTAMP_LEN: usize = 8;
pub const NTP_UNIX_EPOCH_OFFSET_SECS: u64 = 2_208_988_800;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "arm", derive(defmt::Format))]
pub enum NtpError {
    NoServers,
    Dns,
    NoIpv4Address,
    UdpBind,
    UdpSend,
    UdpReceive,
    Timeout,
    InvalidPacket,
    InvalidTimestamp,
    UnexpectedServer,
}

pub fn validate_servers(servers: &[&str]) -> Result<(), NtpError> {
    if servers.is_empty() {
        return Err(NtpError::NoServers);
    }

    if servers.iter().any(|server| server.is_empty()) {
        return Err(NtpError::Dns);
    }

    Ok(())
}

pub fn build_request(nonce: [u8; NTP_TIMESTAMP_LEN]) -> Result<[u8; NTP_PACKET_LEN], NtpError> {
    if nonce.iter().all(|byte| *byte == 0) {
        return Err(NtpError::InvalidTimestamp);
    }

    let mut packet = [0_u8; NTP_PACKET_LEN];
    packet[0] = 0x23;
    packet[40..48].copy_from_slice(&nonce);
    Ok(packet)
}

pub fn parse_response_unix_secs(
    packet: &[u8],
    request_nonce: [u8; NTP_TIMESTAMP_LEN],
) -> Result<u64, NtpError> {
    if packet.len() < NTP_PACKET_LEN {
        return Err(NtpError::InvalidPacket);
    }

    let leap_indicator = packet[0] >> 6;
    if leap_indicator == 3 {
        return Err(NtpError::InvalidPacket);
    }

    let mode = packet[0] & 0b0000_0111;
    if mode != 4 {
        return Err(NtpError::InvalidPacket);
    }

    if packet[1] == 0 || packet[1] >= 16 {
        return Err(NtpError::InvalidPacket);
    }

    if packet[24..32] != request_nonce[..] {
        return Err(NtpError::InvalidPacket);
    }

    let ntp_secs = u32::from_be_bytes([packet[40], packet[41], packet[42], packet[43]]) as u64;
    ntp_secs
        .checked_sub(NTP_UNIX_EPOCH_OFFSET_SECS)
        .ok_or(NtpError::InvalidTimestamp)
}

pub fn unix_timestamp_to_datetime(secs: u64) -> Result<DateTime, NtpError> {
    let seconds_in_day = 86_400_u64;
    let mut days = secs / seconds_in_day;
    let seconds_of_day = secs % seconds_in_day;

    let hour = (seconds_of_day / 3_600) as u8;
    let minute = ((seconds_of_day % 3_600) / 60) as u8;
    let second = (seconds_of_day % 60) as u8;

    let mut year = 1970_u16;
    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if days < days_in_year {
            break;
        }
        days -= days_in_year;
        year = year.checked_add(1).ok_or(NtpError::InvalidTimestamp)?;
        if year > 4095 {
            return Err(NtpError::InvalidTimestamp);
        }
    }

    let month_lengths = month_lengths(year);
    let mut month_index = 0_usize;
    while month_index < month_lengths.len() {
        let month_days = month_lengths[month_index] as u64;
        if days < month_days {
            return Ok(DateTime {
                date: Date {
                    year,
                    month: (month_index + 1) as u8,
                    day: (days + 1) as u8,
                },
                time: Time {
                    hour,
                    minute,
                    second,
                },
            });
        }
        days -= month_days;
        month_index += 1;
    }

    Err(NtpError::InvalidTimestamp)
}

pub fn parse_response_datetime(
    packet: &[u8],
    request_nonce: [u8; NTP_TIMESTAMP_LEN],
) -> Result<DateTime, NtpError> {
    let unix_secs = parse_response_unix_secs(packet, request_nonce)?;
    unix_timestamp_to_datetime(unix_secs)
}

fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn month_lengths(year: u16) -> [u8; 12] {
    let february = if is_leap_year(year) { 29 } else { 28 };
    [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUEST_NONCE: [u8; NTP_TIMESTAMP_LEN] = [1, 2, 3, 4, 5, 6, 7, 8];

    fn response_with_transmit_seconds(ntp_secs: u64) -> [u8; NTP_PACKET_LEN] {
        let mut packet = [0_u8; NTP_PACKET_LEN];
        packet[0] = 0x24;
        packet[1] = 1;
        packet[24..32].copy_from_slice(&REQUEST_NONCE);
        packet[40..44].copy_from_slice(&(ntp_secs as u32).to_be_bytes());
        packet
    }

    #[test]
    fn build_request_sets_client_mode_version_and_nonce() {
        let packet = build_request(REQUEST_NONCE).unwrap();
        assert_eq!(packet.len(), NTP_PACKET_LEN);
        assert_eq!(packet[0], 0x23);
        assert!(packet[1..40].iter().all(|byte| *byte == 0));
        assert_eq!(&packet[40..48], &REQUEST_NONCE);
    }

    #[test]
    fn build_request_rejects_zero_nonce() {
        assert_eq!(
            build_request([0; NTP_TIMESTAMP_LEN]),
            Err(NtpError::InvalidTimestamp)
        );
    }

    #[test]
    fn parse_response_rejects_short_packet() {
        assert_eq!(
            parse_response_unix_secs(&[0_u8; NTP_PACKET_LEN - 1], REQUEST_NONCE),
            Err(NtpError::InvalidPacket)
        );
    }

    #[test]
    fn parse_response_rejects_unsynchronized_li() {
        let mut packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS);
        packet[0] = 0b1100_0100;
        assert_eq!(
            parse_response_unix_secs(&packet, REQUEST_NONCE),
            Err(NtpError::InvalidPacket)
        );
    }

    #[test]
    fn parse_response_rejects_broadcast_mode() {
        let mut packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS);
        packet[0] = 0x25;
        assert_eq!(
            parse_response_unix_secs(&packet, REQUEST_NONCE),
            Err(NtpError::InvalidPacket)
        );
    }

    #[test]
    fn parse_response_rejects_zero_stratum() {
        let mut packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS);
        packet[1] = 0;
        assert_eq!(
            parse_response_unix_secs(&packet, REQUEST_NONCE),
            Err(NtpError::InvalidPacket)
        );
    }

    #[test]
    fn parse_response_rejects_unsynchronized_stratum() {
        let mut packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS);
        packet[1] = 16;
        assert_eq!(
            parse_response_unix_secs(&packet, REQUEST_NONCE),
            Err(NtpError::InvalidPacket)
        );
    }

    #[test]
    fn parse_response_rejects_mismatched_originate_timestamp() {
        let mut packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS);
        packet[31] ^= 0xff;
        assert_eq!(
            parse_response_unix_secs(&packet, REQUEST_NONCE),
            Err(NtpError::InvalidPacket)
        );
    }

    #[test]
    fn parse_response_extracts_unix_epoch() {
        let packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS);
        assert_eq!(parse_response_unix_secs(&packet, REQUEST_NONCE), Ok(0));
    }

    #[test]
    fn parse_response_rejects_pre_unix_timestamp() {
        let packet = response_with_transmit_seconds(NTP_UNIX_EPOCH_OFFSET_SECS - 1);
        assert_eq!(
            parse_response_unix_secs(&packet, REQUEST_NONCE),
            Err(NtpError::InvalidTimestamp)
        );
    }

    #[test]
    fn unix_timestamp_to_datetime_handles_epoch() {
        assert_eq!(
            unix_timestamp_to_datetime(0),
            Ok(DateTime {
                date: Date {
                    year: 1970,
                    month: 1,
                    day: 1
                },
                time: Time {
                    hour: 0,
                    minute: 0,
                    second: 0
                }
            })
        );
    }

    #[test]
    fn unix_timestamp_to_datetime_handles_leap_day() {
        assert_eq!(
            unix_timestamp_to_datetime(1_709_164_800),
            Ok(DateTime {
                date: Date {
                    year: 2024,
                    month: 2,
                    day: 29
                },
                time: Time {
                    hour: 0,
                    minute: 0,
                    second: 0
                }
            })
        );
    }

    #[test]
    fn unix_timestamp_to_datetime_handles_year_2100() {
        assert_eq!(
            unix_timestamp_to_datetime(4_102_444_800),
            Ok(DateTime {
                date: Date {
                    year: 2100,
                    month: 1,
                    day: 1
                },
                time: Time {
                    hour: 0,
                    minute: 0,
                    second: 0
                }
            })
        );
    }

    #[test]
    fn unix_timestamp_to_datetime_rejects_out_of_range() {
        assert_eq!(
            unix_timestamp_to_datetime(u64::MAX),
            Err(NtpError::InvalidTimestamp)
        );
    }

    #[test]
    fn validate_servers_rejects_empty_list() {
        assert_eq!(validate_servers(&[]), Err(NtpError::NoServers));
    }

    #[test]
    fn validate_servers_rejects_empty_server_name() {
        assert_eq!(validate_servers(&["pool.ntp.org", ""]), Err(NtpError::Dns));
    }

    #[test]
    fn validate_servers_accepts_non_empty_names() {
        assert_eq!(
            validate_servers(&["pool.ntp.org", "time.google.com"]),
            Ok(())
        );
    }
}

#[cfg(target_arch = "arm")]
const NTP_SERVER_ATTEMPT_TIMEOUT: embassy_time::Duration = embassy_time::Duration::from_secs(15);

#[cfg(target_arch = "arm")]
pub async fn sync_with_fallback(
    stack: embassy_net::Stack<'_>,
    servers: &[&str],
) -> Result<DateTime, NtpError> {
    validate_servers(servers)?;

    let mut last_error = NtpError::NoServers;
    for server in servers {
        match embassy_time::with_timeout(NTP_SERVER_ATTEMPT_TIMEOUT, sync_once(stack, server)).await
        {
            Ok(Ok(utc)) => return Ok(utc),
            Ok(Err(error)) => {
                defmt::warn!("ntp server sync failed server={} error={:?}", server, error);
                last_error = error;
            }
            Err(_) => {
                defmt::warn!(
                    "ntp server sync timed out server={} error={:?}",
                    server,
                    NtpError::Timeout
                );
                last_error = NtpError::Timeout;
            }
        }
    }

    Err(last_error)
}

#[cfg(target_arch = "arm")]
pub async fn sync_once(stack: embassy_net::Stack<'_>, server: &str) -> Result<DateTime, NtpError> {
    use embassy_net::IpEndpoint;
    use embassy_net::dns::DnsQueryType;
    use embassy_net::udp::{PacketMetadata, UdpSocket};
    use embassy_time::{Duration, Instant, Timer, with_timeout};

    defmt::info!("ntp resolving");
    let addrs = stack
        .dns_query(server, DnsQueryType::A)
        .await
        .map_err(|_| NtpError::Dns)?;

    let remote = addrs
        .iter()
        .next()
        .map(|addr| IpEndpoint::new(*addr, 123))
        .ok_or(NtpError::NoIpv4Address)?;

    let mut rx_meta = [PacketMetadata::EMPTY; 1];
    let mut tx_meta = [PacketMetadata::EMPTY; 1];
    let mut rx_buffer = [0_u8; 128];
    let mut tx_buffer = [0_u8; NTP_PACKET_LEN];
    let mut socket = UdpSocket::new(
        stack,
        &mut rx_meta,
        &mut rx_buffer,
        &mut tx_meta,
        &mut tx_buffer,
    );

    socket.bind(0).map_err(|_| NtpError::UdpBind)?;

    let request_nonce = request_nonce_from_instant(Instant::now());
    let request = build_request(request_nonce)?;
    defmt::info!("ntp querying");
    socket
        .send_to(&request, remote)
        .await
        .map_err(|_| NtpError::UdpSend)?;

    let mut response = [0_u8; 128];
    let (len, metadata) = with_timeout(Duration::from_secs(10), socket.recv_from(&mut response))
        .await
        .map_err(|_| NtpError::Timeout)?
        .map_err(|_| NtpError::UdpReceive)?;

    if metadata.endpoint != remote {
        return Err(NtpError::UnexpectedServer);
    }

    Timer::after_millis(1).await;

    parse_response_datetime(&response[..len], request_nonce)
}

#[cfg(target_arch = "arm")]
fn request_nonce_from_instant(instant: embassy_time::Instant) -> [u8; NTP_TIMESTAMP_LEN] {
    let mut nonce = instant.as_ticks().to_be_bytes();
    if nonce.iter().all(|byte| *byte == 0) {
        nonce[NTP_TIMESTAMP_LEN - 1] = 1;
    }
    nonce
}
