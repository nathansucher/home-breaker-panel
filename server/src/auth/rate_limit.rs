use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

const MAX_BUCKETS: usize = 4096;

pub struct RateLimiter {
    max_attempts: usize,
    window: Duration,
    buckets: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(max_attempts: usize, window: Duration) -> Self {
        Self {
            max_attempts,
            window,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn check_and_record(&self, key: &str) -> Result<(), u64> {
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());

        // Opportunistically prune empty/expired buckets and bound total map size.
        if buckets.len() >= MAX_BUCKETS {
            buckets.retain(|_, q| {
                while let Some(&front) = q.front() {
                    if now.duration_since(front) >= self.window {
                        q.pop_front();
                    } else {
                        break;
                    }
                }
                !q.is_empty()
            });

            if buckets.len() >= MAX_BUCKETS
                && !buckets.contains_key(key)
                && let Some(oldest_key) = buckets
                    .iter()
                    .min_by_key(|(_, q)| q.back().copied().unwrap_or(now))
                    .map(|(k, _)| k.clone())
            {
                buckets.remove(&oldest_key);
            }
        }

        let queue = buckets.entry(key.to_string()).or_default();
        while let Some(&front) = queue.front() {
            if now.duration_since(front) >= self.window {
                queue.pop_front();
            } else {
                break;
            }
        }

        if queue.len() >= self.max_attempts {
            let retry_after = queue
                .front()
                .map(|&oldest| {
                    self.window
                        .saturating_sub(now.duration_since(oldest))
                        .as_secs()
                        .max(1)
                })
                .unwrap_or(self.window.as_secs().max(1));
            return Err(retry_after);
        }

        queue.push_back(now);
        Ok(())
    }
}

pub fn extract_client_ip(
    headers: &HeaderMap,
    peer_addr: Option<SocketAddr>,
    trust_proxy: bool,
) -> String {
    if trust_proxy {
        if let Some(real_ip) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
            let trimmed = real_ip.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }

        // Use the rightmost entry appended by the trusted reverse proxy, not client-supplied leftmost entries.
        if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
            && let Some(rightmost) = xff.rsplit(',').map(str::trim).find(|s| !s.is_empty())
        {
            return rightmost.to_string();
        }
    }

    peer_addr
        .map(|addr| addr.ip().to_string())
        .unwrap_or_else(|| "local".to_string())
}
