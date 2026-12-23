#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duration {
    pub minutes: i64,
    pub start: usize,
    pub end: usize,
    pub material: bool,
}

pub fn find_durations(text: &str) -> Vec<Duration> {
    todo!()
}

pub fn stated_estimate(estimate: Option<i64>, text: &str, video_quantities: &[f64]) -> Option<i64> {
    todo!()
}

pub fn strip_unsaid(title: &str, text: &str) -> String {
    todo!()
}
