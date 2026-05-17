use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=.secrets/wifi.toml");
    println!("cargo:rerun-if-env-changed=BLINDS_ALLOW_ALARM_SERVO_TEST_FIRE");
    println!("cargo:rustc-check-cfg=cfg(blinds_allow_alarm_servo_test_fire)");

    if env::var_os("CARGO_FEATURE_ALARM_SERVO_TEST_FIRE").is_some()
        && let Ok("1") = env::var("BLINDS_ALLOW_ALARM_SERVO_TEST_FIRE").as_deref()
    {
        println!("cargo:rustc-cfg=blinds_allow_alarm_servo_test_fire");
    }

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch != "arm" {
        return;
    }

    let credentials = fs::read_to_string(".secrets/wifi.toml").unwrap_or_else(|err| {
        panic!(".secrets/wifi.toml is required for ARM firmware builds: {err}")
    });
    let ssid = required_value(&credentials, "ssid");
    let password = required_value(&credentials, "password");
    validate_ssid(&ssid);
    validate_password(&password);

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
    let generated = format!(
        "pub const WIFI_SSID: &str = {ssid:?};\npub const WIFI_PASSWORD: &str = {password:?};\n"
    );
    fs::write(Path::new(&out_dir).join("wifi_credentials.rs"), generated)
        .expect("failed to write generated Wi-Fi credentials");
}

fn required_value(contents: &str, key: &str) -> String {
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some((found_key, raw_value)) = line.split_once('=')
            && found_key.trim() == key
        {
            return parse_quoted_value(key, raw_value.trim());
        }
    }

    panic!("{key} is required in .secrets/wifi.toml");
}

fn parse_quoted_value(key: &str, raw: &str) -> String {
    if raw.len() < 2 || !raw.starts_with('"') || !raw.ends_with('"') {
        panic!("{key} must be a double-quoted string in .secrets/wifi.toml");
    }

    let value = &raw[1..raw.len() - 1];
    if value.is_empty() {
        panic!("{key} must not be empty");
    }
    if value.contains(['\n', '\r']) {
        panic!("{key} must not contain newline characters");
    }
    if value.contains(['\\', '"']) {
        panic!("{key} must not contain escapes or embedded quotes; use a plain quoted string");
    }

    value.to_owned()
}

fn validate_ssid(ssid: &str) {
    let len = ssid.len();
    if !(1..=32).contains(&len) {
        panic!("ssid must be 1..=32 bytes");
    }
}

fn validate_password(password: &str) {
    let len = password.len();
    if !password.is_ascii() || !(8..=63).contains(&len) {
        panic!("password must be an 8..=63 byte ASCII WPA passphrase");
    }
}
