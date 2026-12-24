use std::fs;

#[derive(Debug, PartialEq)]
pub struct Battery {
    capacity: u8,
    charging: bool,
    minutes_left: Option<u32>,
}

impl Battery {
    pub fn read() -> Option<Self> {
        fs::read_dir("/sys/class/power_supply")
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().as_encoded_bytes().starts_with(b"BAT"))
            .find_map(|entry| Self::parse(&fs::read_to_string(entry.path().join("uevent")).ok()?))
    }

    fn parse(uevent: &str) -> Option<Self> {
        let field = |name: &str| {
            uevent.lines().find_map(|line| {
                line.strip_prefix("POWER_SUPPLY_")?
                    .strip_prefix(name)?
                    .strip_prefix('=')
            })
        };
        let metric = |energy: &str, charge: &str| {
            field(energy)
                .or_else(|| field(charge))?
                .parse::<f64>()
                .ok()
                .map(f64::abs)
        };

        let status = field("STATUS")?;
        let now = metric("ENERGY_NOW", "CHARGE_NOW");
        let remaining = match status {
            "Charging" => metric("ENERGY_FULL", "CHARGE_FULL")
                .zip(now)
                .map(|(full, now)| (full - now).max(0.0)),
            "Discharging" => now,
            _ => None,
        };
        let rate = metric("POWER_NOW", "CURRENT_NOW").filter(|rate| *rate > 0.0);

        Some(Self {
            capacity: field("CAPACITY")?.parse().ok()?,
            charging: status == "Charging",
            minutes_left: remaining
                .zip(rate)
                .map(|(remaining, rate)| (remaining / rate * 60.0) as u32),
        })
    }
}

pub fn label(battery: Option<&Battery>, detail: bool) -> String {
    let prefix = if battery.is_some_and(|battery| battery.charging) {
        "BAT CH"
    } else {
        "BAT"
    };
    if detail {
        match battery.and_then(|battery| battery.minutes_left) {
            Some(minutes) => format!("{prefix} {:02}:{:02}", minutes / 60, minutes % 60),
            None => format!("{prefix} --:--"),
        }
    } else {
        match battery {
            Some(battery) => format!("{prefix} {}%", battery.capacity),
            None => format!("{prefix} --%"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Battery, label};

    fn labels(uevent: &str) -> [String; 2] {
        let battery = Battery::parse(uevent);
        [false, true].map(|detail| label(battery.as_ref(), detail))
    }

    #[test]
    fn discharging_shows_time_until_empty() {
        let uevent = "POWER_SUPPLY_STATUS=Discharging\nPOWER_SUPPLY_CAPACITY=50\n\
            POWER_SUPPLY_ENERGY_NOW=30000000\nPOWER_SUPPLY_POWER_NOW=12000000\n";
        assert_eq!(labels(uevent), ["BAT 50%", "BAT 02:30"]);
    }

    #[test]
    fn charging_shows_time_until_full_from_charge_counters() {
        let uevent = "POWER_SUPPLY_STATUS=Charging\nPOWER_SUPPLY_CAPACITY=75\n\
            POWER_SUPPLY_CHARGE_FULL_DESIGN=9000000\nPOWER_SUPPLY_CHARGE_FULL=4000000\n\
            POWER_SUPPLY_CHARGE_NOW=3000000\nPOWER_SUPPLY_CURRENT_NOW=2000000\n";
        assert_eq!(labels(uevent), ["BAT CH 75%", "BAT CH 00:30"]);
    }

    #[test]
    fn full_battery_has_no_remaining_time() {
        let uevent = "POWER_SUPPLY_STATUS=Full\nPOWER_SUPPLY_CAPACITY=100\n\
            POWER_SUPPLY_CHARGE_NOW=3625000\nPOWER_SUPPLY_CURRENT_NOW=1000\n";
        assert_eq!(labels(uevent), ["BAT 100%", "BAT --:--"]);
    }

    #[test]
    fn missing_battery_shows_placeholders() {
        assert_eq!(labels(""), ["BAT --%", "BAT --:--"]);
    }
}
