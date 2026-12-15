//! Reading every provider side by side, with a deadline, so one slow or
//! stuck tool never holds up the others or piles up threads.

use std::collections::BTreeSet;
use std::sync::Mutex;

use super::merge::merge_results;
use super::registry::{self, ProviderDef, Read};
use super::{Collected, ProviderError, UsageSnapshot};

/// Collects every provider side by side, so the slowest one sets the refresh
/// time, not the sum. Each time one answers while others are still working,
/// `on_partial` gets the snapshot so far, with the rest listed in `pending`:
/// a first launch fills in tool by tool.
pub(crate) fn collect_usage_snapshot_with(on_partial: impl Fn(&UsageSnapshot)) -> UsageSnapshot {
    collect_all(
        &registry::providers(),
        COLLECT_DEADLINE,
        &RUNNING,
        on_partial,
    )
}

/// Which providers (by id) have a read still going. A read that hangs past the
/// deadline (a locked keyring waiting on a prompt, a stuck child process)
/// keeps its thread; the next refreshes skip that entry instead of starting
/// another, so a long run cannot pile up threads.
static RUNNING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Only the tools in `sources`; the rest count as not set up. For `tokai --mcp`.
pub(crate) fn collect_sources(sources: &[&str]) -> UsageSnapshot {
    let skip: fn() -> Collected = || Err(ProviderError::Missing(String::new()));
    let defs: Vec<ProviderDef> = registry::providers()
        .into_iter()
        .map(|mut def| {
            if !sources.contains(&def.source) {
                def.read = Read::Plain(skip);
            }
            def
        })
        .collect();
    collect_all(&defs, COLLECT_DEADLINE, &RUNNING, |_| {})
}

/// The panel waits 60 s for a refresh; collection stops waiting before that.
const COLLECT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(50);

pub(super) fn collect_all(
    defs: &[ProviderDef],
    deadline: std::time::Duration,
    running: &'static Mutex<BTreeSet<String>>,
    on_partial: impl Fn(&UsageSnapshot),
) -> UsageSnapshot {
    let busy = || running.lock().unwrap_or_else(|p| p.into_inner());
    let mut results: Vec<Option<Collected>> = vec![None; defs.len()];
    let (tx, rx) = std::sync::mpsc::channel::<(usize, Collected)>();
    for (index, def) in defs.iter().enumerate() {
        if !busy().insert(def.id.clone()) {
            results[index] = Some(Err(ProviderError::Io(format!(
                "{} is still answering an earlier refresh",
                def.name
            ))));
            continue;
        }
        let def = def.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            let read = std::panic::AssertUnwindSafe(|| def.collect());
            let result = std::panic::catch_unwind(read).unwrap_or_else(|_| {
                Err(ProviderError::Io(format!("{} collector panicked", def.id)))
            });
            running
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&def.id);
            let _ = tx.send((index, result));
        });
    }
    drop(tx);
    let start = std::time::Instant::now();
    while results.iter().any(Option::is_none) {
        let left = deadline.saturating_sub(start.elapsed());
        let Ok((index, result)) = rx.recv_timeout(left) else {
            break;
        };
        log_result(&defs[index].id, &result);
        results[index] = Some(result);
        if results.iter().any(Option::is_none) {
            on_partial(&merge_results(defs, &results));
        }
    }
    // Tools still working at the deadline count as failed for this refresh;
    // their threads finish on their own and their answers are dropped.
    for (def, slot) in defs.iter().zip(results.iter_mut()) {
        if slot.is_none() {
            log!("[tokai] provider {} timed out", def.id);
            *slot = Some(Err(ProviderError::Io(format!(
                "{} did not answer in {} s",
                def.name,
                deadline.as_secs()
            ))));
        }
    }
    merge_results(defs, &results)
}

fn log_result(source: &str, result: &Collected) {
    match result {
        Ok(bundle) => log!(
            "[tokai] provider {source} ok plan={:?} type={:?} limits={} models={} confidence={:?}",
            bundle.provider.plan,
            bundle.provider.account_type,
            bundle.provider.limits.len(),
            bundle.models.len(),
            bundle.confidence
        ),
        Err(err @ ProviderError::Missing(_)) => {
            log!("[tokai] provider {source} not set up: {err}")
        }
        Err(err) => log!("[tokai] provider {source} failed: {err}"),
    }
}
