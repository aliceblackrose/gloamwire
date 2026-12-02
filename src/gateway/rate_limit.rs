use std::{collections::VecDeque, time::Duration};

use tokio::{sync::Mutex, time::Instant};

const WINDOW: Duration = Duration::from_secs(60);
const MAX_EVENTS: usize = 120;
const HEARTBEAT_RESERVE: usize = 5;
const NORMAL_EVENT_LIMIT: usize = MAX_EVENTS - HEARTBEAT_RESERVE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutboundPriority {
    Normal,
    Heartbeat,
}

#[derive(Debug, Default)]
pub(crate) struct GatewayRateLimiter {
    events: Mutex<VecDeque<Instant>>,
}

impl GatewayRateLimiter {
    /// Acquires an outbound slot, waiting when necessary.
    ///
    /// This is used only by connection-lifecycle traffic and heartbeats. Public
    /// send events use [`Self::try_acquire`] so waiting cannot prevent callers
    /// from polling the Gateway receive/heartbeat loop.
    pub(crate) async fn acquire(&self, priority: OutboundPriority) {
        loop {
            match self.try_acquire(priority).await {
                Some(retry_after) => {
                    #[cfg(feature = "tracing")]
                    tracing::debug!(
                        target: "gloamwire::gateway",
                        priority = ?priority,
                        retry_after_ms = %retry_after.as_millis(),
                        "waiting for Discord Gateway outbound rate-limit capacity"
                    );
                    tokio::time::sleep(retry_after).await;
                }
                None => return,
            }
        }
    }

    /// Attempts to reserve an outbound slot without sleeping.
    ///
    /// Returns the duration until a slot is expected to become available when
    /// the per-connection window is full.
    pub(crate) async fn try_acquire(&self, priority: OutboundPriority) -> Option<Duration> {
        let mut events = self.events.lock().await;
        let now = Instant::now();

        while events
            .front()
            .is_some_and(|instant| now.duration_since(*instant) >= WINDOW)
        {
            events.pop_front();
        }

        let limit = match priority {
            OutboundPriority::Normal => NORMAL_EVENT_LIMIT,
            OutboundPriority::Heartbeat => MAX_EVENTS,
        };

        if events.len() < limit {
            events.push_back(now);
            return None;
        }

        // A normal send may need several slots to expire when heartbeats
        // have consumed their reserve. Wait for the last required expiry.
        let retry_after = events
            .get(events.len() - limit)
            .map(|instant| (*instant + WINDOW).saturating_duration_since(now));

        #[cfg(feature = "tracing")]
        if let Some(retry_after) = retry_after {
            tracing::trace!(
                target: "gloamwire::gateway",
                priority = ?priority,
                retry_after_ms = %retry_after.as_millis(),
                "Discord Gateway outbound rate limit reached"
            );
        }

        retry_after
    }
}

#[cfg(test)]
mod tests {
    use super::{GatewayRateLimiter, MAX_EVENTS, NORMAL_EVENT_LIMIT, OutboundPriority, WINDOW};
    use std::time::Duration;
    use tokio::time::Instant;

    #[tokio::test]
    async fn normal_retry_waits_for_all_required_expirations() {
        let limiter = GatewayRateLimiter::default();
        let now = Instant::now();
        let oldest = now - Duration::from_secs(30);
        {
            let mut events = limiter.events.lock().await;
            events.extend(std::iter::repeat_n(oldest, MAX_EVENTS - NORMAL_EVENT_LIMIT));
            events.extend(std::iter::repeat_n(now, NORMAL_EVENT_LIMIT));
        }

        let before = Instant::now();
        let retry = limiter
            .try_acquire(OutboundPriority::Normal)
            .await
            .expect("normal capacity exhausted");
        let after = Instant::now();
        let deadline = now + WINDOW;
        assert!(retry >= deadline.saturating_duration_since(after));
        assert!(retry <= deadline.saturating_duration_since(before));
        assert_eq!(limiter.events.lock().await.len(), MAX_EVENTS);
    }

    #[tokio::test]
    async fn normal_sends_preserve_heartbeat_capacity() {
        let limiter = GatewayRateLimiter::default();

        for _ in 0..NORMAL_EVENT_LIMIT {
            assert!(
                limiter
                    .try_acquire(OutboundPriority::Normal)
                    .await
                    .is_none()
            );
        }

        assert!(
            limiter
                .try_acquire(OutboundPriority::Normal)
                .await
                .is_some()
        );
        assert!(
            limiter
                .try_acquire(OutboundPriority::Heartbeat)
                .await
                .is_none()
        );
    }
}
