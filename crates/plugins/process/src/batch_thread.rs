//! One batch of calls into one part, on a thread of its own in the plugin
//! process: the calls share one instance of the plugin, as in OTTY before
//! the process. The thread waits for the plugin's load, tells OTTY when
//! each call begins, and each host wait that moves a call's deadline, as
//! OTTY watches the call from outside.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use otty_plugin_host::agents::prices::PriceList;
use otty_plugin_host::agents::provider::GivenKey as PartGivenKey;
use otty_plugin_host::{CallBatch, CallError, LoadedPlugin};
use otty_plugin_types::Refusal;

use crate::message::{
    AgentCall, BatchRef, FromProcess, GivenKey, PartCall, ProviderCall,
};
use crate::outbox::Outbox;
use crate::plugin_slot::PluginSlot;
use crate::price_asks::{OttyPrices, PriceAsks};
use crate::server::{caught, value_of};

/// One call for a batch: its request number and the call.
pub(crate) struct BatchWork {
    /// The request number.
    pub(crate) id: u64,
    /// The call.
    pub(crate) call: PartCall,
}

/// What a batch thread needs to answer: the channel and OTTY's prices.
struct Answering {
    outbox: Outbox,
    asks: Arc<PriceAsks>,
    running: Arc<AtomicU64>,
}

/// Starts the thread of the batch `batch` of the plugin of `slot`; its
/// calls are sent to what it gives, and it ends once that is dropped.
pub(crate) fn start_batch(
    slot: Arc<PluginSlot>,
    batch: &BatchRef,
    outbox: Outbox,
    asks: Arc<PriceAsks>,
) -> Sender<BatchWork> {
    let (sender, calls) = mpsc::channel();
    let batch = batch.clone();
    let answering = Answering {
        outbox: outbox.clone(),
        asks,
        running: Arc::new(AtomicU64::new(0)),
    };

    let started = thread::Builder::new()
        .name("otty-plugin-batch".to_string())
        .spawn(move || match slot.wait() {
            Ok(plugin) => run_batch(&plugin, &batch, &calls, &answering),
            Err(reason) => {
                for work in calls {
                    answering.outbox.answer(work.id, Err(reason.clone()));
                }
            },
        });

    if let Err(error) = started {
        log::warn!("no thread for a batch of plugin calls: {error}");
    }
    sender
}

/// Answers each call of `calls` in one batch of `plugin`; after a panic
/// the next call gets a new batch, as after a failed call.
fn run_batch(
    plugin: &LoadedPlugin,
    batch: &BatchRef,
    calls: &Receiver<BatchWork>,
    answering: &Answering,
) {
    let mut opened = open(plugin, batch, answering);

    for work in calls {
        answering.running.store(work.id, Ordering::Relaxed);
        answering.outbox.began(work.id);
        let prices: Arc<dyn PriceList> = Arc::new(OttyPrices::new(
            work.id,
            answering.outbox.clone(),
            Arc::clone(&answering.asks),
        ));

        let answer = caught(|| match &mut opened {
            Ok(calls) => run_call(calls, work.call, &prices),
            Err(error) => value_of(&Err::<(), _>(error.clone())),
        });
        let answer = match answer {
            Ok(answer) => answer,
            Err(panicked) => {
                opened = open(plugin, batch, answering);
                Err(panicked)
            },
        };

        answering.outbox.answer(work.id, answer);
    }
}

/// The batch of calls into the part of `batch`, which tells OTTY before
/// each host wait of the running call how long it may wait. A panic while
/// it opens fails its calls, as an error to start does.
fn open<'plugin>(
    plugin: &'plugin LoadedPlugin,
    batch: &BatchRef,
    answering: &Answering,
) -> Result<CallBatch<'plugin>, CallError> {
    caught(|| open_batch(plugin, batch, answering))
        .unwrap_or_else(|panicked| Err(CallError::Start(panicked.to_string())))
}

/// [`open`], which may panic.
fn open_batch<'plugin>(
    plugin: &'plugin LoadedPlugin,
    batch: &BatchRef,
    answering: &Answering,
) -> Result<CallBatch<'plugin>, CallError> {
    let outbox = answering.outbox.clone();
    let running = Arc::clone(&answering.running);

    let calls = plugin
        .start_calls(&batch.part)?
        .with_wait_listener(Arc::new(move |wait| {
            outbox.send(&FromProcess::Waiting {
                id: running.load(Ordering::Relaxed),
                up_to: wait,
            });
        }));

    Ok(match batch.starts_programs {
        true => calls,
        false => calls.without_programs(),
    })
}

/// Runs `call` in `batch`, with `prices` for a read that prices tokens;
/// the JSON of what the call gives.
fn run_call(
    batch: &mut CallBatch<'_>,
    call: PartCall,
    prices: &Arc<dyn PriceList>,
) -> Result<serde_json::Value, Refusal> {
    match call {
        PartCall::Agent(call) => run_agent_call(batch, call, prices),
        PartCall::Provider(call) => run_provider_call(batch, call, prices),
    }
}

fn run_agent_call(
    batch: &mut CallBatch<'_>,
    call: AgentCall,
    prices: &Arc<dyn PriceList>,
) -> Result<serde_json::Value, Refusal> {
    let calls = batch.agent();

    match call {
        AgentCall::Profiles => {
            value_of(&calls.and_then(|mut calls| calls.profiles()))
        },
        AgentCall::Detect { profile } => {
            value_of(&calls.and_then(|mut calls| calls.detect(&profile)))
        },
        AgentCall::Version { profile } => {
            value_of(&calls.and_then(|mut calls| calls.version(&profile)))
        },
        AgentCall::SessionPlaces { profile } => value_of(
            &calls.and_then(|mut calls| calls.session_places(&profile)),
        ),
        AgentCall::ReadSessions { profile, item } => value_of(
            &calls.and_then(|mut calls| calls.read_sessions(&profile, &item)),
        ),
        AgentCall::SpendPlaces { profile } => {
            value_of(&calls.and_then(|mut calls| calls.spend_places(&profile)))
        },
        AgentCall::ReadSpend { profile, item } => {
            value_of(&calls.and_then(|mut calls| {
                calls.read_spend(&profile, &item, prices)
            }))
        },
        AgentCall::Launch { profile, session } => {
            value_of(&calls.and_then(|mut calls| {
                calls.launch(&profile, session.as_deref())
            }))
        },
    }
}

fn run_provider_call(
    batch: &mut CallBatch<'_>,
    call: ProviderCall,
    prices: &Arc<dyn PriceList>,
) -> Result<serde_json::Value, Refusal> {
    let calls = batch.provider();

    match call {
        ProviderCall::Accounts { folders } => {
            value_of(&calls.and_then(|mut calls| calls.accounts(&folders)))
        },
        ProviderCall::ReadUsage { account, given } => {
            let given = given_keys(&given);
            value_of(&calls.and_then(|mut calls| {
                calls.read_usage(&account, &given, prices)
            }))
        },
        ProviderCall::ReadBill {
            account,
            given,
            days,
        } => {
            let given = given_keys(&given);
            value_of(
                &calls.and_then(|mut calls| {
                    calls.read_bill(&account, &given, &days)
                }),
            )
        },
        ProviderCall::LogIn { folder } => {
            value_of(&calls.and_then(|mut calls| calls.log_in(&folder)))
        },
    }
}

/// The keys the user gave, each with its slot, as the part gets them: as
/// text without the spaces around it; a blank key is left out, as OTTY
/// never sends one.
fn given_keys(given: &[GivenKey]) -> Vec<PartGivenKey> {
    given
        .iter()
        .filter_map(|given| {
            let key = given.key.trim();
            if key.is_empty() {
                return None;
            }

            Some(PartGivenKey {
                slot: given.slot.clone(),
                key: key.to_string(),
            })
        })
        .collect()
}
