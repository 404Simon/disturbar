use std::fs;

const KIB_PER_GIB: f64 = 1024.0 * 1024.0;

pub fn read_used_gib() -> Option<f64> {
    parse_used_gib(&fs::read_to_string("/proc/meminfo").ok()?)
}

pub fn label(used_gib: Option<f64>) -> String {
    match used_gib {
        Some(used) => format!("MEM {used:.1} GiB"),
        None => "MEM --".to_owned(),
    }
}

fn parse_used_gib(meminfo: &str) -> Option<f64> {
    let kib = |field: &str| {
        meminfo
            .lines()
            .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))?
            .split_whitespace()
            .next()?
            .parse::<f64>()
            .ok()
    };
    Some((kib("MemTotal")? - kib("MemAvailable")?) / KIB_PER_GIB)
}

#[cfg(test)]
mod tests {
    use super::{label, parse_used_gib};

    #[test]
    fn computes_used_memory() {
        let meminfo = "MemTotal:       2097152 kB\nMemAvailable:    1048576 kB\n";
        assert_eq!(label(parse_used_gib(meminfo)), "MEM 1.0 GiB");
    }

    #[test]
    fn missing_field_shows_placeholder() {
        assert_eq!(label(parse_used_gib("MemTotal: 2097152 kB\n")), "MEM --");
    }
}
