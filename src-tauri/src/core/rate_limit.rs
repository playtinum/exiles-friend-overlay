//! The Trade Site's rate limits (spec 0004, "The search"): pure, tested with
//! given instants and header values. After the limiter of LazyPoe2's
//! `trade.rs` (GPL-3.0, ADR 0005).
//!
//! The Trade Site answers every request with its limits, e.g.
//! `X-Rate-Limit-Rules: Ip`, `X-Rate-Limit-Ip: 5:10:60,15:60:300`
//! (max:period:penalty, in seconds) and `X-Rate-Limit-Ip-State: 1:10:0,...`
//! (hits:period:seconds still restricted). A request that would break a
//! limit is not sent; the caller is told how long to wait. Nothing is queued.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// One limit: at most `max` requests in `period`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rule {
    max: usize,
    period: Duration,
}

/// The limits of one kind of request, as the Trade Site last gave them, and
/// when requests of that kind were sent.
#[derive(Debug)]
pub struct Limiter {
    rules: Vec<Rule>,
    sent: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

impl Limiter {
    /// Starts with `(max, period in seconds)` rules, used until the site
    /// tells its own.
    pub fn new(rules: &[(usize, u64)]) -> Self {
        Limiter {
            rules: rules.iter().map(|&(max, secs)| Rule { max, period: Duration::from_secs(secs) }).collect(),
            sent: VecDeque::new(),
            blocked_until: None,
        }
    }

    /// Seconds to wait before the next request, or `None` when it can go now.
    /// Keeps one request of margin per rule: the user's own use of the site
    /// and other tools count against the same limits.
    pub fn wait(&mut self, now: Instant) -> Option<u64> {
        if let Some(until) = self.blocked_until {
            if until > now {
                return Some((until - now).as_secs() + 1);
            }
            self.blocked_until = None;
        }
        let longest = self.rules.iter().map(|r| r.period).max().unwrap_or_default();
        while self.sent.front().is_some_and(|&t| now.duration_since(t) > longest) {
            self.sent.pop_front();
        }
        self.rules
            .iter()
            .filter_map(|rule| {
                let recent: Vec<_> = self.sent.iter().filter(|&&t| now.duration_since(t) < rule.period).collect();
                (recent.len() + 1 >= rule.max.max(2)).then(|| (rule.period - now.duration_since(*recent[0])).as_secs() + 1)
            })
            .max()
    }

    /// Records a request sent at `now`.
    pub fn sent(&mut self, now: Instant) {
        self.sent.push_back(now);
    }

    /// No request of this kind for `seconds` from `now` (a `429` answer).
    pub fn block(&mut self, now: Instant, seconds: u64) {
        self.blocked_until = Some(now + Duration::from_secs(seconds));
    }

    /// Takes over the limits of a response. `header` returns a header's value
    /// by its lower-case name. Without usable limit headers nothing changes.
    pub fn learn(&mut self, header: &dyn Fn(&str) -> Option<String>, now: Instant) {
        let Some(policies) = header("x-rate-limit-rules") else { return };
        let parse = |s: String| -> Vec<Vec<u64>> {
            s.split(',').map(|r| r.split(':').filter_map(|n| n.trim().parse().ok()).collect()).collect()
        };
        let mut rules = Vec::new();
        for policy in policies.split(',').map(|p| p.trim().to_ascii_lowercase()).filter(|p| !p.is_empty()) {
            let limits = header(&format!("x-rate-limit-{policy}")).map(parse).unwrap_or_default();
            let states = header(&format!("x-rate-limit-{policy}-state")).map(parse).unwrap_or_default();
            for (i, limit) in limits.iter().enumerate() {
                let [max, period, ..] = limit[..] else { continue };
                if max == 0 || period == 0 {
                    continue;
                }
                rules.push(Rule { max: max as usize, period: Duration::from_secs(period) });
                // Already restricted (the state's third number): wait as long as the site says.
                if let Some(&[_, _, restricted]) = states.get(i).map(|s| &s[..]) {
                    if restricted > 0 {
                        self.block(now, restricted);
                    }
                }
            }
        }
        if !rules.is_empty() {
            self.rules = rules;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string())
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn waits_before_the_limit() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(3, 10)]);
        assert_eq!(limiter.wait(now), None);
        limiter.sent(now);
        assert_eq!(limiter.wait(now), None);
        limiter.sent(now);
        // 2 sent of 3: the margin keeps the third for the user's own use of the site.
        assert_eq!(limiter.wait(now + secs(1)), Some(10));
        assert_eq!(limiter.wait(now + secs(11)), None);
    }

    #[test]
    fn the_longest_wait_of_all_rules_counts() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(3, 10), (4, 60)]);
        for i in 0..3 {
            limiter.sent(now + secs(i * 20));
        }
        // 40 s in: the 10 s rule has 1 recent request, the 60 s rule 3 of 4.
        assert_eq!(limiter.wait(now + secs(41)), Some(20));
        assert_eq!(limiter.wait(now + secs(61)), None);
    }

    #[test]
    fn a_rule_of_one_request_still_lets_one_through() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(1, 5)]);
        assert_eq!(limiter.wait(now), None);
        limiter.sent(now);
        assert_eq!(limiter.wait(now + secs(1)), Some(5));
        assert_eq!(limiter.wait(now + secs(6)), None);
    }

    #[test]
    fn a_block_holds_until_its_time() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(5, 10)]);
        limiter.block(now, 77);
        assert_eq!(limiter.wait(now), Some(78));
        assert_eq!(limiter.wait(now + secs(76)), Some(2));
        assert_eq!(limiter.wait(now + secs(77)), None);
        assert_eq!(limiter.wait(now + secs(78)), None);
    }

    #[test]
    fn learns_the_sites_rules() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(100, 1)]);
        limiter.learn(
            &headers(&[
                ("x-rate-limit-rules", "Ip"),
                ("x-rate-limit-ip", "3:10:60,15:60:300"),
                ("x-rate-limit-ip-state", "1:10:0,1:60:0"),
            ]),
            now,
        );
        assert_eq!(limiter.rules, [Rule { max: 3, period: secs(10) }, Rule { max: 15, period: secs(60) }]);
        limiter.sent(now);
        limiter.sent(now);
        assert_eq!(limiter.wait(now + secs(1)), Some(10));
    }

    #[test]
    fn learns_several_policies_and_a_restriction() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(5, 10)]);
        limiter.learn(
            &headers(&[
                ("x-rate-limit-rules", "Ip,Account"),
                ("x-rate-limit-ip", "5:10:60"),
                ("x-rate-limit-ip-state", "6:10:42"),
                ("x-rate-limit-account", "3:5:60"),
                ("x-rate-limit-account-state", "1:5:0"),
            ]),
            now,
        );
        assert_eq!(limiter.rules, [Rule { max: 5, period: secs(10) }, Rule { max: 3, period: secs(5) }]);
        assert_eq!(limiter.wait(now), Some(43));
    }

    #[test]
    fn unusable_headers_change_nothing() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(5, 10)]);
        limiter.learn(&headers(&[]), now);
        limiter.learn(&headers(&[("x-rate-limit-rules", "Ip")]), now);
        limiter.learn(&headers(&[("x-rate-limit-rules", "Ip"), ("x-rate-limit-ip", "garbage,0:0:0,:")]), now);
        assert_eq!(limiter.rules, [Rule { max: 5, period: secs(10) }]);
        assert_eq!(limiter.wait(now), None);
    }

    #[test]
    fn old_requests_are_forgotten() {
        let now = Instant::now();
        let mut limiter = Limiter::new(&[(3, 10)]);
        limiter.sent(now);
        limiter.sent(now);
        assert_eq!(limiter.wait(now + secs(11)), None);
        assert!(limiter.sent.is_empty());
    }
}
