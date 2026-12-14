//! What OTTY knows about coding agents and, apart from them, the accounts
//! of providers, with no agent or provider named in its code: the parts
//! of plugins read them (spec 2026-11-19-agent-plugins, Decision 1, and
//! spec 2026-11-23-accounts-apart-from-profiles).
//!
//! Each agent implements [`Agent`]: it says how to find its default
//! [`Profile`], whether a profile is connected, and how to start or continue
//! a session, and it reads the sessions, the spend and the statistics of a
//! profile from its files ([`Agent::sessions`], [`Agent::spend`],
//! [`Agent::session_stats`]). [`projects`] groups the sessions of all
//! profiles by their folder.
//!
//! [`profiles`] gives the list of profiles to show: the default profile of
//! each agent with the changes the user saved, and the profiles the user
//! added; the app keeps both in the saved profiles. OTTY looks for no other
//! folder of an agent (spec 2026-11-23, Decision 4). [`find_program`] tells
//! where an agent's program is, its name or one of its program places,
//! and the app tells the agent with [`Agent::start_program_from`]. An agent
//! tells its version from its session files with [`Agent::version`], else
//! the app asks its program. The dialog that adds a profile gets its folder
//! from [`proposed_config_dir`] and [`create_config_dir`], and checks what
//! the user typed with [`check_profile_name`] and
//! [`check_profile_config_dir`].
//!
//! [`Agent::spend`] counts the tokens a profile spent from its session
//! files into [`Spend`]: by day, project and model, by the days of the
//! user's time zone that the app gives as a [`LocalNow`]. The money of a
//! profile comes from its agent part (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 3): the cost the
//! agent wrote, as it is, else the tokens priced by the part at the API
//! price of the model it asks OTTY's [`ApiPrices`] for, on a subscription
//! too. The prices are the [`PriceTable`] that a [`PriceSource`] reads from
//! the LiteLLM price table, fetched at most once a day, or from its kept
//! copy: each model at the price of who served it, else at its maker's
//! ([`PriceTable::price_of`]). OTTY never multiplies tokens by prices: it
//! adds up the money of the answers, [`ModelTokens::money`] and
//! [`MoneyTotal::of_models`]. Each reader counts the records it saw and
//! understood; when the newest session files are not understood, the count
//! fails with [`SourceError::FormatChanged`], whose [`FormatChange`] names
//! the agent's version and gives a report with no value of a record.
//!
//! An agent makes the [`SessionStats`] of one session and the
//! [`ProjectStats`] of one project folder over the whole history: a
//! plugin part gives the answers as rows, each naming its session and
//! project with its money, and OTTY sums them with the same dedupe as the
//! totals.
//!
//! Limits, credits and bills belong to an [`Account`]: a subscription, a
//! key or an organization at a provider (spec
//! 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 8). Each
//! provider part finds its own accounts (`find_accounts` of
//! `otty-agents-plugins`), in the folders of the shown profiles of the
//! agent parts of its own plugin that its manifest names, and gives each a
//! stable id ([`AccountKey`]). OTTY joins no accounts: two plugins that
//! read one provider give two accounts (Decision 1).
//! `read_account_usage` reads the [`Balance`]
//! of a key or the [`Limits`] of a subscription through the part that
//! found it, in the folders it was found in, and `read_bill` reads the
//! real [`Bill`] of an organization the same way. Where a part reads the
//! usage from is its business; a reading names the [`UsagePart`]s it could
//! not read, and with no way that works the read fails with its error
//! (spec 2026-11-16-agents-mode, Decision 19). Nothing links the tokens of a profile to an account: an
//! account's money is only what its provider tells. Accounts are not
//! added by hand (Decision 10).
//!
//! An [`OwnLogin`] is OTTY's own login of a provider part (Decision 6):
//! a folder of OTTY's own, `<data dir>/accounts/<id>/`, where the agent's
//! official login command ran, `log_in_command`. The part finds
//! accounts there as in a profile folder ([`FoundIn::OwnLogin`],
//! `own_login_accounts`); the folder is never a profile.
//!
//! What the user must do for an agent or a provider comes from its part
//! as a [`PartNeed`], in the language the host tells the part: a profile
//! nobody is logged in with ([`ProfileStatus::NotLoggedIn`]), an account
//! whose login expired ([`Account::needs`]), or a read that waits for the
//! user ([`SourceError::NeedsUser`]). A key a part asks for is a
//! [`GivenKey`]: OTTY keeps only its [`KeyRef`], the file or the variable
//! that holds it, which the app saves for the account in the saved profiles,
//! and gives it to the part's next reads under its slot.
//!
//! Every command a part returns for a terminal tab the user sees, the
//! [`Agent::launch`] of a session, the login of an [`OwnLogin`] and the
//! command of a need, runs as the part gave it, its program started from
//! where OTTY found it: a plugin has full access (ADR 0002). An
//! [`AgentCommand`] shows whole, every variable and every word quoted.
//!
//! [`read_session_stats`] and [`read_project_stats`] find the source of
//! an agent with [`agent_of`] and read through it, as `read_bill` does;
//! [`profile_status`] tells the state of a profile.
//!
//! The [`Registry`] is the one list of the agents and providers OTTY knows
//! right now: names, icons, usage pages and hosts come only from it (spec
//! 2026-11-19-agent-plugins, "Links in the interface"). The parts of the
//! plugins that are on fill it (`registry_of`).
//!
//! The agent and provider parts of plugins are called in
//! `otty-agents-plugins` (issue 14 of spec
//! 2026-11-27-agents-review-followups): its `PluginAgent` is an agent
//! part as an [`Agent`], and its `PluginProvider` finds and reads the
//! accounts of a provider part. It turns what the parts answer into the
//! types of this crate, and counts the files a part lists with
//! [`FileMemory`], [`count_spend`] and [`read_session_files`], so this
//! crate builds without the plugin engine. The list prices are in
//! `prices/`.
//!
//! The crate knows nothing about the window and reads no environment
//! itself: the app passes in an [`AgentEnv`] with the home folder, and runs
//! the blocking calls on a background thread.
//!
//! The `fixtures` feature adds the module `fixtures`: values for the tests
//! of the crates that use this one.

mod account;
mod account_usage;
mod agent;
mod balance;
mod bill;
mod command;
mod config_dir;
mod dollars;
mod env;
mod error;
mod file_memory;
mod file_stamp;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod given_key;
mod launch_error;
mod limits;
mod local_time;
mod money_estimate;
mod own_login;
mod part_need;
mod percent;
mod prices;
mod profile;
mod profile_check;
mod profile_list;
mod program_place;
mod project;
mod provider;
mod record_format;
mod registry;
mod session;
mod session_files;
mod source_id;
mod spend;
mod spend_files;
mod spend_tally;
mod stats;
mod stats_tally;
#[cfg(test)]
mod testing;
mod token_count;
mod usage_part;
mod walk;

pub use crate::account::{Account, AccountKey, AccountKind, FoundIn};
pub use crate::account_usage::{AccountUsage, FoundAccounts};
pub use crate::agent::{
    Agent, AgentEntry, AgentId, AgentInstall, ConfigFolder, agent_of,
};
pub use crate::balance::{Amount, Balance, KeyLimit};
pub use crate::bill::{Bill, BillDays, DayCost};
pub use crate::command::AgentCommand;
pub use crate::config_dir::{
    CreateConfigDirError, create_config_dir, proposed_config_dir,
};
pub use crate::dollars::Dollars;
pub use crate::env::AgentEnv;
pub use crate::error::{SourceError, Unavailable, Unexpected};
pub use crate::file_memory::FileMemory;
pub use crate::file_stamp::FileStamp;
pub use crate::given_key::{
    GivenKey, GivenSecret, KeyRef, KeySecret, read_given_keys,
};
pub use crate::launch_error::LaunchError;
pub use crate::limits::{
    Billing, Credits, ExtraUsage, LimitWindow, Limits, UsageWindows, WindowId,
};
pub use crate::local_time::{LocalNow, days_before};
pub use crate::money_estimate::{AnswerCost, MoneyByKind, MoneyTotal};
pub use crate::own_login::{OwnLogin, is_own_login_folder};
pub use crate::part_need::{KeyAsk, PartNeed, PartNeedAction};
pub use crate::percent::Percent;
pub use crate::prices::api_prices::ApiPrices;
pub use crate::prices::price_source::{FetchedPrices, KeptPrices, PriceSource};
pub use crate::prices::price_table::{
    LongPromptPrice, ModelPrice, PriceTable, TokenPrices,
};
pub use crate::profile::{Profile, ProfileId, ProfileStatus};
pub use crate::profile_check::{
    ProfileInputError, check_profile_config_dir, check_profile_name,
};
pub use crate::profile_list::{
    DefaultProfileChanges, profile_status, profiles,
};
pub use crate::program_place::{ProgramPlace, find_program};
pub use crate::project::{Project, ProjectSession, projects};
pub use crate::provider::{LogInWith, ProviderEntry, ProviderId, ProviderRef};
pub use crate::record_format::{FormatChange, RecordCounts, RecordFormat};
pub use crate::registry::Registry;
pub use crate::session::{AgentSession, SessionId};
pub use crate::session_files::{
    FoundSession, PanelFiles, panel_files, read_session_files,
};
pub use crate::source_id::SourceId;
pub use crate::spend::{
    DaySpend, HourSpend, ModelTokens, ProjectModelTokens, ProjectTokens, Spend,
};
pub use crate::spend_files::{
    CountedAnswer, FileSpend, count_spend, read_every_file,
};
pub use crate::stats::{
    ProjectStats, SessionStats, read_project_stats, read_session_stats,
};
pub use crate::stats_tally::{project_stats, session_stats};
pub use crate::token_count::TokenCount;
pub use crate::usage_part::UsagePart;
pub use crate::walk::{Answer, SourceFailure};
