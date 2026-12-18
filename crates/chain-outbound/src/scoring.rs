/// Computes composite route utility balancing throughput, TTFB responsiveness, reliability, and hop count.
#[must_use]
pub fn compute_route_utility(throughput_kbps: u32, ttfb_ms: u32, success_rate: f64, hops_len: usize) -> f64 {
    let ttfb_penalty = 1.0 + (f64::from(ttfb_ms) / 350.0).powf(1.3);
    let hop_factor = if hops_len <= 1 {
        1.0
    } else {
        0.92_f64.powi(i32::try_from(hops_len - 1).unwrap_or(1))
    };
    success_rate.clamp(0.0, 1.0) * (f64::from(throughput_kbps) / ttfb_penalty) * hop_factor
}

/// Converts composite route utility into a bounded integer score for ranking and reports.
#[must_use]
pub fn compute_route_score_u32(throughput_kbps: u32, ttfb_ms: u32, success_rate: f64, hops_len: usize) -> u32 {
    let raw = compute_route_utility(throughput_kbps, ttfb_ms, success_rate, hops_len).round();
    if !raw.is_finite() || raw <= 0.0 {
        return 0;
    }
    if raw >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    raw as u32
}

/// Evaluates effective utility while preserving pure-throughput behavior when TTFB is unmeasured (`0`).
#[must_use]
pub(crate) fn effective_path_utility(throughput_kbps: u32, ttfb_ms: u32, hops_len: usize) -> u64 {
    if ttfb_ms == 0 {
        return u64::from(throughput_kbps);
    }
    u64::from(compute_route_score_u32(throughput_kbps, ttfb_ms, 1.0, hops_len))
}
