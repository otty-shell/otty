//! A batch of calls into one part of a plugin in the plugin process, such
//! as one refresh of one profile: each call of the contract is a named
//! request, answered on the calling thread. The calls of a batch share
//! one instance of the plugin in the process, so the plugin keeps nothing
//! between batches.

use std::sync::Arc;

use otty_plugin_host::agents::agent::{
    Answers, Command, Place, PlaceItem, Profile, ProfilePlace, ProfileStatus,
    ReadError, Session,
};
use otty_plugin_host::agents::prices::PriceList;
use otty_plugin_host::agents::provider::{
    Account, AccountNumbers, Bill, DayRange, Found, LoginFolder,
};
use otty_plugin_host::{CallError, KeyText, PartKind, PartRef};
use serde::de::DeserializeOwned;

use crate::message::{
    AgentCall, BatchRef, GivenKey, PartCall, ProviderCall, Request,
};
use crate::running_plugin::RunningPlugin;

/// A batch of calls into one part of a running plugin.
pub struct CallBatch<'plugin> {
    plugin: &'plugin RunningPlugin,
    part: PartRef,
    starts_programs: bool,
    id: u64,
    is_open: bool,
}

impl<'plugin> CallBatch<'plugin> {
    /// The part the calls are for.
    pub fn part(&self) -> &PartRef {
        &self.part
    }

    /// The calls of the agent contract, for an agent part.
    pub fn agent(&mut self) -> Result<AgentCalls<'_, 'plugin>, CallError> {
        self.check_kind(PartKind::Agent)?;

        Ok(AgentCalls { batch: self })
    }

    /// The calls of the provider contract, for a provider part.
    pub fn provider(
        &mut self,
    ) -> Result<ProviderCalls<'_, 'plugin>, CallError> {
        self.check_kind(PartKind::Provider)?;

        Ok(ProviderCalls { batch: self })
    }

    pub(crate) fn new(plugin: &'plugin RunningPlugin, part: PartRef) -> Self {
        Self {
            plugin,
            part,
            starts_programs: true,
            id: plugin.process().new_batch_id(),
            is_open: false,
        }
    }

    /// The same batch, whose calls start no program and no hidden
    /// terminal, as while Agents mode is away.
    pub fn without_programs(mut self) -> Self {
        self.starts_programs = false;

        self
    }

    fn check_kind(&self, asked: PartKind) -> Result<(), CallError> {
        match self.part.kind() == asked {
            true => Ok(()),
            false => Err(CallError::OtherKind {
                part: self.part.clone(),
                asked,
            }),
        }
    }

    /// Asks `call` of the process and waits for what it gives; a part that
    /// prices tokens while it reads asks `prices`.
    fn call<T: DeserializeOwned>(
        &mut self,
        call: PartCall,
        prices: Option<&Arc<dyn PriceList>>,
    ) -> Result<T, CallError> {
        self.is_open = true;
        let batch = BatchRef {
            id: self.id,
            plugin: self.plugin.handle(),
            part: self.part.clone(),
            starts_programs: self.starts_programs,
        };

        self.plugin
            .process()
            .ask::<Result<T, CallError>>(Request::Call { batch, call }, prices)
            .map_err(|error| error.call_error())?
    }
}

impl Drop for CallBatch<'_> {
    /// The process lets the batch's instance go.
    fn drop(&mut self) {
        if self.is_open {
            self.plugin
                .process()
                .tell(Request::EndBatch { batch: self.id });
        }
    }
}

/// The calls of the agent contract into one agent part, within one
/// [`CallBatch`]. An `Err` is a trap, a missed deadline, the memory cap or
/// a stop of the process; what the part itself answers, such as a
/// [`ReadError`], is in the `Ok` value.
pub struct AgentCalls<'batch, 'plugin> {
    batch: &'batch mut CallBatch<'plugin>,
}

impl AgentCalls<'_, '_> {
    /// The agent's default config folder, the place marked default.
    pub fn profiles(&mut self) -> Result<Vec<ProfilePlace>, CallError> {
        self.call(AgentCall::Profiles)
    }

    /// Whether `profile` can be used: found, not logged in, or its folder
    /// is gone.
    pub fn detect(
        &mut self,
        profile: &Profile,
    ) -> Result<ProfileStatus, CallError> {
        self.call(AgentCall::Detect {
            profile: profile.clone(),
        })
    }

    /// The agent's version written in the profile's newest files.
    pub fn version(
        &mut self,
        profile: &Profile,
    ) -> Result<Option<String>, CallError> {
        self.call(AgentCall::Version {
            profile: profile.clone(),
        })
    }

    /// Where the profile's sessions are.
    pub fn session_places(
        &mut self,
        profile: &Profile,
    ) -> Result<Vec<Place>, CallError> {
        self.call(AgentCall::SessionPlaces {
            profile: profile.clone(),
        })
    }

    /// What one file or database of a session place tells about its
    /// sessions.
    pub fn read_sessions(
        &mut self,
        profile: &Profile,
        item: &PlaceItem,
    ) -> Result<Result<Vec<Session>, ReadError>, CallError> {
        self.call(AgentCall::ReadSessions {
            profile: profile.clone(),
            item: item.clone(),
        })
    }

    /// Where the profile's answers are.
    pub fn spend_places(
        &mut self,
        profile: &Profile,
    ) -> Result<Vec<Place>, CallError> {
        self.call(AgentCall::SpendPlaces {
            profile: profile.clone(),
        })
    }

    /// Every answer in one file or database of a spend place, each priced
    /// by the part: the cost the agent wrote, else its tokens at the price
    /// `prices` gives when the part asks.
    pub fn read_answers(
        &mut self,
        profile: &Profile,
        item: &PlaceItem,
        prices: &Arc<dyn PriceList>,
    ) -> Result<Result<Answers, ReadError>, CallError> {
        let call = PartCall::Agent(AgentCall::ReadAnswers {
            profile: profile.clone(),
            item: item.clone(),
        });

        self.batch.call(call, Some(prices))
    }

    /// The command that starts a new session, or continues `session`.
    pub fn launch(
        &mut self,
        profile: &Profile,
        session: Option<&str>,
    ) -> Result<Command, CallError> {
        self.call(AgentCall::Launch {
            profile: profile.clone(),
            session: session.map(String::from),
        })
    }

    fn call<T: DeserializeOwned>(
        &mut self,
        call: AgentCall,
    ) -> Result<T, CallError> {
        self.batch.call(PartCall::Agent(call), None)
    }
}

/// The calls of the provider contract into one provider part, within one
/// [`CallBatch`]. Each call gives the part its login folders; the keys the
/// user gave for an account go with their slots, and the process gives
/// the part only a handle to each.
pub struct ProviderCalls<'batch, 'plugin> {
    batch: &'batch mut CallBatch<'plugin>,
}

impl ProviderCalls<'_, '_> {
    /// The accounts the part finds in `folders`, and its needs that
    /// belong to no account.
    pub fn accounts(
        &mut self,
        folders: &[LoginFolder],
    ) -> Result<Found, CallError> {
        self.call(
            ProviderCall::Accounts {
                folders: folders.to_vec(),
            },
            None,
        )
    }

    /// The numbers of `account` right now, read in the folders it was
    /// found in with the keys of `given`, each with its slot; the part may
    /// price tokens at `prices`. A slow reading is paced in the process.
    pub fn numbers(
        &mut self,
        account: &Account,
        given: &[(String, KeyText)],
        prices: &Arc<dyn PriceList>,
    ) -> Result<Result<AccountNumbers, ReadError>, CallError> {
        let call = ProviderCall::Numbers {
            account: account.clone(),
            given: given_keys(given),
        };

        self.call(call, Some(prices))
    }

    /// The bill of the organization `account` over `days`, read with the
    /// keys of `given`, each with its slot.
    pub fn read_bill(
        &mut self,
        account: &Account,
        given: &[(String, KeyText)],
        days: &DayRange,
    ) -> Result<Result<Bill, ReadError>, CallError> {
        let call = ProviderCall::ReadBill {
            account: account.clone(),
            given: given_keys(given),
            days: days.clone(),
        };

        self.call(call, None)
    }

    /// The agent's official login command pointed at OTTY's own login
    /// folder `folder`; `None` from a part that offers no "Log in with".
    pub fn log_in(
        &mut self,
        folder: &str,
    ) -> Result<Option<Command>, CallError> {
        let call = ProviderCall::LogIn {
            folder: folder.to_string(),
        };

        self.call(call, None)
    }

    fn call<T: DeserializeOwned>(
        &mut self,
        call: ProviderCall,
        prices: Option<&Arc<dyn PriceList>>,
    ) -> Result<T, CallError> {
        self.batch.call(PartCall::Provider(call), prices)
    }
}

/// The keys of `given` as they cross to the process.
fn given_keys(given: &[(String, KeyText)]) -> Vec<GivenKey> {
    given
        .iter()
        .map(|(slot, key)| GivenKey {
            slot: slot.clone(),
            key: key.as_str().to_string(),
        })
        .collect()
}
