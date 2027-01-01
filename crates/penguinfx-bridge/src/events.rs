//! Event transports: SSE, WebSocket and Webhook.
//!
//! One QQ account feeds every downstream bot. The bridge never decides who
//! answers, so delivery is a concurrent broadcast: every subscriber receives
//! the identical event text, and only the subscription side — transport,
//! queue depth, self-message policy — is per instance.
//!
//! Event payloads stay byte-identical to what the protocol layer produced.
//! No instance tag, no extra field: a downstream that validates the Milky
//! shape strictly sees exactly what it saw before.
//!
//! Queues are bounded. A stalled consumer loses events instead of growing
//! memory without limit; the loss is counted per instance and reported in the
//! log, never injected into the payload.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::config::Dispatch;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Sse,
    Ws,
}

impl Kind {
    fn transport(self) -> &'static str {
        match self {
            Kind::Sse => "sse",
            Kind::Ws => "ws",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Kind::Sse => "sse",
            Kind::Ws => "ws",
        }
    }
}

struct Sub {
    id: u64,
    inst: usize,
    kind: Kind,
    tx: SyncSender<Arc<str>>,
    dropped: Arc<AtomicU64>,
}

struct Hook {
    inst: usize,
    tx: SyncSender<Arc<str>>,
    dropped: Arc<AtomicU64>,
}

static SUBS: Mutex<Vec<Sub>> = Mutex::new(Vec::new());
static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static BALANCE: Mutex<Vec<f64>> = Mutex::new(Vec::new());
static DELIVERED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Register one downstream connection and hand back its bounded receiver.
pub(crate) fn register(kind: Kind, inst: usize) -> (u64, Receiver<Arc<str>>) {
    let cap = crate::config::event_queue();
    let (tx, rx) = mpsc::sync_channel::<Arc<str>>(cap);
    let dropped = Arc::new(AtomicU64::new(0));
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);

    if let Ok(mut subs) = SUBS.lock() {
        subs.push(Sub {
            id,
            inst,
            kind,
            tx,
            dropped,
        });
    }

    if let Some(instance) = crate::config::instance(inst) {
        eprintln!(
            "[bridge] {} subscriber attached instance={}",
            kind.label(),
            instance.id
        );
    }
    (id, rx)
}

pub(crate) fn unregister(id: u64) {
    if let Ok(mut subs) = SUBS.lock() {
        if let Some(pos) = subs.iter().position(|s| s.id == id) {
            let sub = subs.remove(pos);
            let lost = sub.dropped.load(Ordering::Relaxed);
            let name = crate::config::instance(sub.inst)
                .map(|i| i.id.clone())
                .unwrap_or_default();
            eprintln!(
                "[bridge] {} subscriber detached instance={} dropped={}",
                sub.kind.label(),
                name,
                lost
            );
        }
    }
}

fn push(slot: &mut Vec<(usize, u64)>, inst: usize, n: u64) {
    if let Some(entry) = slot.iter_mut().find(|(i, _)| *i == inst) {
        entry.1 = entry.1.saturating_add(n);
    } else {
        slot.push((inst, n));
    }
}

fn deliver(text: &str, self_sent: bool, dispatch: Dispatch) {
    let shared: Arc<str> = Arc::from(text);
    match dispatch {
        Dispatch::Broadcast => deliver_broadcast(&shared, self_sent),
        Dispatch::Balance => deliver_balanced(&shared, self_sent),
    }
}

/// Everyone gets the same bytes, each through its own bounded queue.
fn deliver_broadcast(shared: &Arc<str>, self_sent: bool) {
    let mut reached: Vec<usize> = Vec::new();

    if let Ok(mut subs) = SUBS.lock() {
        subs.retain(|sub| {
            let Some(instance) = crate::config::instance(sub.inst) else {
                return false;
            };
            if !instance.uses(sub.kind.transport()) {
                return true;
            }
            if self_sent && instance.ignore_self_message {
                return true;
            }
            match sub.tx.try_send(shared.clone()) {
                Ok(()) => {
                    reached.push(sub.inst);
                    true
                }
                Err(TrySendError::Full(_)) => {
                    sub.dropped.fetch_add(1, Ordering::Relaxed);
                    true
                }
                Err(TrySendError::Disconnected(_)) => false,
            }
        });
    }

    if let Ok(mut hooks) = HOOKS.lock() {
        hooks.retain(|hook| {
            let Some(instance) = crate::config::instance(hook.inst) else {
                return false;
            };
            if self_sent && instance.ignore_self_message {
                return true;
            }
            match hook.tx.try_send(shared.clone()) {
                Ok(()) => {
                    reached.push(hook.inst);
                    true
                }
                Err(TrySendError::Full(_)) => {
                    hook.dropped.fetch_add(1, Ordering::Relaxed);
                    true
                }
                Err(TrySendError::Disconnected(_)) => false,
            }
        });
    }

    reached.sort_unstable();
    reached.dedup();
    for idx in reached {
        bump_delivered(idx);
    }
}

/// Exactly one instance gets each event, chosen by weight among the instances
/// that can actually take it right now.
fn deliver_balanced(shared: &Arc<str>, self_sent: bool) {
    let weights = candidates(self_sent);
    let slots = crate::config::runtime().instances.len();
    let Some(selected) = pick(&weights, slots) else {
        return;
    };

    let mut delivered = false;
    if let Ok(mut subs) = SUBS.lock() {
        subs.retain(|sub| {
            if sub.inst != selected {
                return true;
            }
            match sub.tx.try_send(shared.clone()) {
                Ok(()) => {
                    delivered = true;
                    true
                }
                Err(TrySendError::Full(_)) => {
                    sub.dropped.fetch_add(1, Ordering::Relaxed);
                    true
                }
                Err(TrySendError::Disconnected(_)) => false,
            }
        });
    }
    if let Ok(mut hooks) = HOOKS.lock() {
        hooks.retain(|hook| {
            if hook.inst != selected {
                return true;
            }
            match hook.tx.try_send(shared.clone()) {
                Ok(()) => {
                    delivered = true;
                    true
                }
                Err(TrySendError::Full(_)) => {
                    hook.dropped.fetch_add(1, Ordering::Relaxed);
                    true
                }
                Err(TrySendError::Disconnected(_)) => false,
            }
        });
    }

    if delivered {
        bump_delivered(selected);
    }
}

/// Instances that can take this event right now, with their weights.
///
/// "Can take it" means: a live subscriber or webhook worker exists, the
/// instance does not suppress self-sent traffic, and its weight is positive.
/// Routing to a bot that is not connected would just lose the event, so dead
/// instances are not candidates.
fn candidates(self_sent: bool) -> Vec<(usize, f64)> {
    let mut live: Vec<usize> = Vec::new();
    if let Ok(subs) = SUBS.lock() {
        for sub in subs.iter() {
            if !live.contains(&sub.inst) {
                live.push(sub.inst);
            }
        }
    }
    if let Ok(hooks) = HOOKS.lock() {
        for hook in hooks.iter() {
            if !live.contains(&hook.inst) {
                live.push(hook.inst);
            }
        }
    }

    live.sort_unstable();
    live.into_iter()
        .filter_map(|idx| {
            let instance = crate::config::instance(idx)?;
            if !(instance.weight > 0.0) {
                return None;
            }
            if self_sent && instance.ignore_self_message {
                return None;
            }
            Some((idx, instance.weight))
        })
        .collect()
}

/// Smooth weighted round robin: exact ratios, no random source, no long runs
/// of the same instance while another one sits idle.
fn pick(weights: &[(usize, f64)], slots: usize) -> Option<usize> {
    if weights.is_empty() || slots == 0 {
        return None;
    }
    let total: f64 = weights.iter().map(|(_, w)| *w).sum();
    if !(total > 0.0) {
        return Some(weights[0].0);
    }

    let mut current = match BALANCE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if current.len() != slots {
        current.clear();
        current.resize(slots, 0.0);
    }

    let mut best = weights[0].0;
    let mut best_value = f64::NEG_INFINITY;
    for (idx, weight) in weights {
        if *idx >= slots {
            continue;
        }
        current[*idx] += *weight;
        if current[*idx] > best_value {
            best_value = current[*idx];
            best = *idx;
        }
    }
    current[best] -= total;
    // Keep the state bounded so an instance that reconnects after a while
    // cannot arrive with a burst of accumulated credit.
    for value in current.iter_mut() {
        *value = value.clamp(-total, total);
    }
    Some(best)
}

fn bump_delivered(inst: usize) {
    if let Ok(mut counts) = DELIVERED.lock() {
        let slots = crate::config::runtime().instances.len();
        if counts.len() != slots {
            counts.resize(slots, 0);
        }
        if let Some(slot) = counts.get_mut(inst) {
            *slot = slot.saturating_add(1);
        }
    }
}

pub(crate) fn publish_json(value: &Value) {
    deliver(&value.to_string(), false, crate::config::dispatch());
}

/// Hand one packet event to the dispatcher, honouring each instance's
/// self-message policy.
pub(crate) fn publish_packet(text: &str, self_sent: bool) {
    deliver(text, self_sent, crate::config::dispatch());
}

pub(crate) fn init() {
    let rt = crate::config::runtime();
    let cap = rt.event_queue;

    for (idx, instance) in rt.instances.iter().enumerate() {
        if !instance.uses("webhook") {
            continue;
        }
        if instance.webhook_url.is_empty() {
            eprintln!(
                "[bridge] instance {} selects webhook but webhook_url is empty",
                instance.id
            );
            continue;
        }
        spawn_hook(
            idx,
            &instance.id,
            &instance.webhook_url,
            &instance.webhook_token,
            cap,
        );
    }

    let summary: Vec<String> = rt
        .instances
        .iter()
        .map(|i| format!("{}[{}]", i.id, i.transports.join("+")))
        .collect();
    eprintln!(
        "[bridge] config {} -> dispatch={} instances: {}",
        rt.source,
        rt.dispatch.label(),
        summary.join(", ")
    );

    spawn_monitor();
}

fn spawn_hook(inst: usize, id: &str, url: &str, token: &str, cap: usize) {
    let (tx, rx) = mpsc::sync_channel::<Arc<str>>(cap);
    let dropped = Arc::new(AtomicU64::new(0));
    if let Ok(mut hooks) = HOOKS.lock() {
        hooks.push(Hook { inst, tx, dropped });
    }

    let url = url.to_string();
    let token = token.to_string();
    let name = id.to_string();
    thread::spawn(move || {
        let client = match reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[bridge] webhook client for {name} init failed: {e}");
                return;
            }
        };

        while let Ok(body) = rx.recv() {
            let mut req = client
                .post(&url)
                .header("content-type", "application/json")
                .body(body.to_string());
            if !token.is_empty() {
                req = req.header("authorization", format!("Bearer {token}"));
            }
            if let Err(e) = req.send() {
                eprintln!("[bridge] webhook post for {name} failed: {e}");
            }
        }
    });
}

/// Report queue loss per instance once a minute. Counters live in the log
/// rather than in a response body so no extra field ever reaches a client.
fn spawn_monitor() {
    thread::spawn(|| {
        let mut reported: Vec<(usize, u64)> = Vec::new();
        let mut last_delivered: Vec<u64> = Vec::new();
        loop {
            thread::sleep(Duration::from_secs(60));

            let mut totals: Vec<(usize, u64)> = Vec::new();
            if let Ok(subs) = SUBS.lock() {
                for sub in subs.iter() {
                    push(&mut totals, sub.inst, sub.dropped.load(Ordering::Relaxed));
                }
            }
            if let Ok(hooks) = HOOKS.lock() {
                for hook in hooks.iter() {
                    push(&mut totals, hook.inst, hook.dropped.load(Ordering::Relaxed));
                }
            }

            for (inst, total) in totals {
                let seen = reported
                    .iter()
                    .find(|(i, _)| *i == inst)
                    .map(|(_, n)| *n)
                    .unwrap_or(0);
                if total > seen {
                    if let Some(instance) = crate::config::instance(inst) {
                        eprintln!(
                            "[bridge] instance {} dropped {} events total (slow consumer)",
                            instance.id, total
                        );
                    }
                    if let Some(entry) = reported.iter_mut().find(|(i, _)| *i == inst) {
                        entry.1 = total;
                    } else {
                        reported.push((inst, total));
                    }
                }
            }

            // Delivered rate per instance. This is the number to tune weights
            // against: it is measured, not assumed.
            let delivered = DELIVERED
                .lock()
                .map(|counts| counts.clone())
                .unwrap_or_default();
            if last_delivered.len() != delivered.len() {
                last_delivered.resize(delivered.len(), 0);
            }
            for (inst, total) in delivered.iter().enumerate() {
                let previous = last_delivered[inst];
                let delta = total.saturating_sub(previous);
                if delta == 0 {
                    continue;
                }
                if let Some(instance) = crate::config::instance(inst) {
                    eprintln!(
                        "[bridge] instance {} delivered {} events in 60s ({} per second, total {})",
                        instance.id,
                        delta,
                        delta as f64 / 60.0,
                        total
                    );
                }
            }
            last_delivered = delivered;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{self, Instance, Runtime};
    use std::time::Duration;

    /// The subscriber registry and the round-robin state are process-wide, so
    /// these tests must not interleave.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn reset_balance() {
        if let Ok(mut current) = BALANCE.lock() {
            current.clear();
        }
    }

    fn install_pair() {
        let _ = config::install(Runtime {
            addr: "127.0.0.1:0".to_string(),
            ws_path: "/ws".to_string(),
            pins_file: String::new(),
            event_queue: 4,
            dispatch: Dispatch::Broadcast,
            require_manifest_pass: false,
            instances: vec![
                Instance {
                    id: "quiet".to_string(),
                    token: "quiet-token".to_string(),
                    transports: vec!["sse".to_string()],
                    webhook_url: String::new(),
                    webhook_token: String::new(),
                    ignore_self_message: true,
                    weight: 1.0,
                },
                Instance {
                    id: "eager".to_string(),
                    token: "eager-token".to_string(),
                    transports: vec!["sse".to_string()],
                    webhook_url: String::new(),
                    webhook_token: String::new(),
                    ignore_self_message: false,
                    weight: 1.0,
                },
            ],
            source: "<test>".to_string(),
        });
    }

    #[test]
    fn broadcast_is_shared_and_self_policy_is_per_instance() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        install_pair();

        let (quiet_id, quiet_rx) = register(Kind::Sse, 0);
        let (eager_id, eager_rx) = register(Kind::Sse, 1);

        let text = r#"{"type":"packet","cmd":"trpc.msg.olpush.OlPushService.MsgPush"}"#;

        // Self-sent packet: the quiet instance suppresses it, the eager one
        // still sees the exact same bytes.
        publish_packet(text, true);
        assert_eq!(&*eager_rx.recv().unwrap(), text);
        assert!(quiet_rx.recv_timeout(Duration::from_millis(50)).is_err());

        // Foreign packet: both receive, and both receive the same allocation,
        // so a broadcast never copies the payload per subscriber.
        publish_packet(text, false);
        let a = quiet_rx.recv().unwrap();
        let b = eager_rx.recv().unwrap();
        assert_eq!(&*a, text);
        assert!(Arc::ptr_eq(&a, &b));

        unregister(quiet_id);
        unregister(eager_id);
    }

    #[test]
    fn full_queue_drops_instead_of_blocking() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        install_pair();
        let (id, rx) = register(Kind::Sse, 0);

        for _ in 0..10 {
            publish_packet("{}", false);
        }
        // Queue depth is 4 from the installed runtime: the first four survive
        // and the rest are dropped, never blocking the receive loop.
        let mut seen = 0;
        while rx.try_recv().is_ok() {
            seen += 1;
        }
        assert_eq!(seen, 4);
        unregister(id);
    }

    #[test]
    fn balance_sends_each_event_to_exactly_one_instance() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        install_pair();
        reset_balance();

        let (quiet_id, quiet_rx) = register(Kind::Sse, 0);
        let (eager_id, eager_rx) = register(Kind::Sse, 1);

        for _ in 0..6 {
            deliver("{}", false, Dispatch::Balance);
        }

        let mut quiet = 0;
        let mut eager = 0;
        while quiet_rx.try_recv().is_ok() {
            quiet += 1;
        }
        while eager_rx.try_recv().is_ok() {
            eager += 1;
        }

        // Six events, two equal-weight instances: every event lands once, and
        // the split is exact rather than merely probable.
        assert_eq!(quiet + eager, 6);
        assert_eq!((quiet, eager), (3, 3));

        unregister(quiet_id);
        unregister(eager_id);
    }

    #[test]
    fn balance_skips_instances_that_suppress_self_messages() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        install_pair();
        reset_balance();

        let (quiet_id, quiet_rx) = register(Kind::Sse, 0);
        let (eager_id, eager_rx) = register(Kind::Sse, 1);

        for _ in 0..3 {
            deliver("{}", true, Dispatch::Balance);
        }

        let mut quiet = 0;
        let mut eager = 0;
        while quiet_rx.try_recv().is_ok() {
            quiet += 1;
        }
        while eager_rx.try_recv().is_ok() {
            eager += 1;
        }

        assert_eq!(quiet, 0);
        assert_eq!(eager, 3);

        unregister(quiet_id);
        unregister(eager_id);
    }

    #[test]
    fn weighted_pick_keeps_the_exact_ratio() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_balance();

        let weights = vec![(0usize, 2.0f64), (1usize, 1.0f64)];
        let mut counts = [0usize; 2];
        for _ in 0..6 {
            let picked = pick(&weights, 2).expect("a candidate must be picked");
            counts[picked] += 1;
        }
        assert_eq!(counts, [4, 2]);
    }

    #[test]
    fn pick_returns_none_without_candidates() {
        assert!(pick(&[], 2).is_none());
        assert!(pick(&[(0, 1.0)], 0).is_none());
    }
}
