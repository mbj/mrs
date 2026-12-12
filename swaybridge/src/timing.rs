pub fn milliseconds(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[derive(Default)]
pub struct Timing {
    total: std::time::Duration,
    max: std::time::Duration,
}

impl Timing {
    pub fn record(&mut self, elapsed: std::time::Duration) {
        self.total += elapsed;
        self.max = self.max.max(elapsed);
    }

    pub fn format(&self, count: u32) -> String {
        format!(
            "avg {:.2} max {:.2}",
            milliseconds(self.total.checked_div(count).unwrap_or_default()),
            milliseconds(self.max),
        )
    }
}
