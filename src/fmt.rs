pub fn dec(v: impl Into<f64>, places: usize) -> String {
    format!("{:.places$}", v.into()).replace('.', ",")
}

pub fn bytes(n: u64) -> String {
    const K: f64 = 1024.0;
    let f = n as f64;
    if f >= K * K * K * K {
        format!("{} TB", dec(f / (K * K * K * K), 2))
    } else if f >= K * K * K {
        format!("{} GB", dec(f / (K * K * K), 1))
    } else if f >= K * K {
        format!("{:.0} MB", f / (K * K))
    } else {
        format!("{:.0} KB", f / K)
    }
}

pub static BITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn net_speed(bps: f64) -> String {
    if !BITS.load(std::sync::atomic::Ordering::Relaxed) {
        return speed(bps);
    }
    let b = bps.max(0.0) * 8.0;
    if b >= 1.0e9 {
        format!("{} Gbps", dec(b / 1.0e9, 1))
    } else if b >= 1.0e6 {
        format!("{} Mbps", dec(b / 1.0e6, 1))
    } else if b >= 1000.0 {
        format!("{:02.0} Kbps", b / 1000.0)
    } else {
        format!("{b:02.0} bps")
    }
}

pub fn speed(bps: f64) -> String {
    if bps >= 1_048_576_000.0 {
        format!("{} GB/s", dec(bps / 1_073_741_824.0, 1))
    } else if bps >= 1_048_576.0 {
        format!("{} MB/s", dec(bps / 1_048_576.0, 1))
    } else if bps >= 1024.0 {
        format!("{:02.0} KB/s", bps / 1024.0)
    } else {
        format!("{:02.0} B/s", bps.max(0.0))
    }
}

pub fn duration(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    if d > 0 {
        format!("{d}d {h}h {m}min")
    } else if h > 0 {
        format!("{h}h {m}min")
    } else {
        format!("{m}min")
    }
}
