//! The profiles of the agents: each shown profile with what was read of
//! it, the hidden ones, the projects made from their sessions, the
//! versions of the agents' programs, the reads of the profiles themselves
//! (spec Decisions 5, 9, 10 and 16), and what the buttons of a profile and
//! the profile dialog do.
//!
//! A profile the user hid is not read (spec 2026-11-19, Decision 7): it is
//! kept apart from the shown ones with nothing read of it. A profile knows
//! nothing of an account (spec 2026-11-23-accounts-apart-from-profiles,
//! Decision 1).

pub(crate) mod profile_actions;
pub(crate) mod profile_changes;
pub(crate) mod profile_dialog;
pub(crate) mod profile_state;
pub(crate) mod program_version;
pub(crate) mod spend;

use std::path::Path;
use std::time::SystemTime;

use otty_agents::{AgentId, PartNeedAction, Profile, ProfileStatus, Project};

use self::profile_state::ProfileState;
use crate::freshness::{ReadState, Which};
use crate::saved_profiles::SavedProfiles;
use crate::types::{LoadedProfile, LoadedSessions, LoadedSpend, LoadedVersion};

/// The profiles and what was read of them.
#[derive(Default)]
pub(crate) struct Profiles {
    shown: Vec<ProfileState>,
    hidden: Vec<Profile>,
    projects: Vec<Project>,
    reads: ReadState,
    is_reload_wanted: bool,
    sessions_wanted: Vec<Profile>,
    versions_asked: Vec<AgentId>,
    program_versions: Vec<(AgentId, String)>,
}

impl Profiles {
    /// The profiles, in their order.
    pub(crate) fn shown(&self) -> &[ProfileState] {
        &self.shown
    }

    /// The profiles the user hid, in their order. Nothing of them is read.
    pub(crate) fn hidden_profiles(&self) -> &[Profile] {
        &self.hidden
    }

    /// The projects of every profile's sessions, the latest first.
    pub(crate) fn projects(&self) -> &[Project] {
        &self.projects
    }

    /// Whether the profiles were read at least once.
    pub(crate) fn is_loaded(&self) -> bool {
        self.reads.read_at().is_some()
    }

    /// Whether the profiles are being read.
    pub(crate) fn is_loading(&self) -> bool {
        self.reads.is_reading()
    }

    /// Whether the latest read of the profiles ended less than the period
    /// of the timer before `now`.
    pub(crate) fn are_fresh(&self, now: SystemTime) -> bool {
        !self.reads.is_wanted(Which::Stale(now))
    }

    /// The shown profile `profile`, with what was read of it. A profile
    /// is found by its agent and config folder, so a value from before an
    /// edit of its name finds it too.
    pub(crate) fn get(&self, profile: &Profile) -> Option<&ProfileState> {
        self.shown
            .iter()
            .find(|shown| is_same_profile(shown.profile(), profile))
    }

    /// The shown profile of `agent` named `name`.
    pub(crate) fn named(
        &self,
        agent: &AgentId,
        name: &str,
    ) -> Option<&ProfileState> {
        self.shown.iter().find(|shown| {
            shown.profile().agent() == agent && shown.profile().name() == name
        })
    }

    /// The hidden profile of `agent` named `name`.
    pub(crate) fn hidden_named(
        &self,
        agent: &AgentId,
        name: &str,
    ) -> Option<&Profile> {
        self.hidden
            .iter()
            .find(|profile| profile.agent() == agent && profile.name() == name)
    }

    /// Every profile, hidden ones too: the names and folders a new or
    /// edited profile is checked against.
    pub(crate) fn all(&self) -> Vec<&Profile> {
        self.shown
            .iter()
            .map(ProfileState::profile)
            .chain(&self.hidden)
            .collect()
    }

    /// The project of `folder`, while it is in the list.
    pub(crate) fn project(&self, folder: &Path) -> Option<&Project> {
        self.projects
            .iter()
            .find(|project| project.folder() == folder)
    }

    /// Whether the folder of a project no longer exists, as the last read
    /// of any profile found.
    pub(crate) fn is_missing(&self, folder: &Path) -> bool {
        self.shown.iter().any(|shown| {
            shown
                .missing_folders()
                .iter()
                .any(|missing| missing == folder)
        })
    }

    /// Whether a session of `profile` can be started: the profile is shown
    /// and its program was found.
    pub(crate) fn can_start(&self, profile: &Profile) -> bool {
        self.get(profile).is_some_and(ProfileState::can_start)
    }

    /// Whether `profile` can log in: nobody is logged in with it and the
    /// need its agent part gives runs a command, its login.
    pub(crate) fn can_log_in(&self, profile: &Profile) -> bool {
        self.get(profile).is_some_and(|shown| {
            matches!(
                shown.status(),
                ProfileStatus::NotLoggedIn(Some(need))
                    if matches!(need.action(), PartNeedAction::Run(_))
            )
        })
    }

    /// The profiles a new session can start with, in their order.
    pub(crate) fn startable(&self) -> Vec<&Profile> {
        self.shown
            .iter()
            .filter(|shown| shown.can_start())
            .map(ProfileState::profile)
            .collect()
    }

    /// Whether `profile` is still shown: an answer of a read of a profile
    /// no longer shown is dropped.
    pub(crate) fn is_shown(&self, profile: &Profile) -> bool {
        self.get(profile).is_some()
    }

    /// The version of the agent's program for `shown`: from its session
    /// files, else as the program told it.
    pub(crate) fn version_of<'a>(
        &'a self,
        shown: &'a ProfileState,
    ) -> Option<&'a str> {
        let agent = shown.profile().agent();
        let from_program = self
            .program_versions
            .iter()
            .find(|(asked, _)| asked == agent)
            .map(|(_, version)| version.as_str());

        shown.version().or(from_program)
    }

    /// Start a read of the profiles; `false` when one is on its way.
    pub(crate) fn start_loading(&mut self) -> bool {
        self.reads.start()
    }

    /// Start a read of the profiles after the saved profiles changed; `false`
    /// when one is on its way: it may have read the file before the change,
    /// so another read follows it.
    pub(crate) fn start_reload(&mut self) -> bool {
        if self.start_loading() {
            return true;
        }

        self.is_reload_wanted = true;
        false
    }

    /// End the read of the profiles that stopped before it answered. The
    /// profiles shown stay as they are, and so does the time of the last
    /// read that answered: profiles never read stay unread and are read
    /// again when the mode opens.
    pub(crate) fn end_stopped_read(&mut self) {
        self.reads.end();
    }

    /// Whether a read must follow the one that just ended, and forget it.
    pub(crate) fn take_reload_wanted(&mut self) -> bool {
        std::mem::take(&mut self.is_reload_wanted)
    }

    /// Take the profiles a read at `read_at` found, `loaded` shown and
    /// `hidden` hidden, and return the profiles whose sessions to read. A
    /// profile that was shown before, the same agent with the same config
    /// folder, keeps its sessions and its tokens until they are read again,
    /// so the lists do not go empty during a refresh or after an edit of
    /// its name. A profile whose config folder is gone has nothing to read.
    pub(crate) fn apply_read(
        &mut self,
        loaded: Vec<LoadedProfile>,
        hidden: Vec<Profile>,
        read_at: SystemTime,
    ) -> Vec<Profile> {
        let mut earlier = std::mem::take(&mut self.shown);
        let mut to_read = Vec::new();

        for LoadedProfile {
            profile,
            status,
            version,
        } in loaded
        {
            let mut shown =
                ProfileState::new(profile, status).with_version(version);
            let position = earlier.iter().position(|old| {
                is_same_profile(old.profile(), shown.profile())
            });
            if let Some(position) = position {
                shown.take_reads_of(earlier.swap_remove(position));
            }
            if !shown.has_config_dir() {
                shown.forget_reads();
            } else if shown.start_session_read() {
                to_read.push(shown.profile().clone());
            }

            self.shown.push(shown);
        }

        self.hidden = hidden;
        self.reads.end_at(read_at);
        self.sessions_wanted.clear();
        self.rebuild_projects();

        to_read
    }

    /// Hide each shown profile `saved`, the new content of the saved profiles,
    /// hides: it leaves the shown ones with what was read of it, and its
    /// sessions leave the projects. A profile it shows again is read with
    /// the next read of the profiles.
    pub(crate) fn hide_as_saved(&mut self, saved: &SavedProfiles) {
        let (hidden, shown): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shown)
            .into_iter()
            .partition(|shown| saved.is_profile_hidden(shown.profile()));

        self.shown = shown;
        self.hidden
            .extend(hidden.into_iter().map(|state| state.profile().clone()));
        self.rebuild_projects();
    }

    /// Start asking the program of `agent` for its version; `false` when
    /// it was asked before in this run.
    pub(crate) fn start_version_read(&mut self, agent: &AgentId) -> bool {
        if self.versions_asked.contains(agent) {
            return false;
        }

        self.versions_asked.push(agent.clone());
        true
    }

    /// Take the version the program of `agent` told, for its profiles with
    /// no version from their sessions, for the rest of the run.
    pub(crate) fn apply_program_version(&mut self, loaded: LoadedVersion) {
        let Some(version) = loaded.version else {
            return;
        };

        self.program_versions
            .retain(|(agent, _)| *agent != loaded.agent);
        self.program_versions.push((loaded.agent, version));
    }

    /// Read the sessions of `profile` again the next time Agents mode
    /// opens: a session it started may have made a new project.
    pub(crate) fn read_sessions_later(&mut self, profile: Profile) {
        if !self.sessions_wanted.contains(&profile) {
            self.sessions_wanted.push(profile);
        }
    }

    /// Start a read of the sessions of each profile
    /// [`Self::read_sessions_later`] asked for that is shown, whose config
    /// folder is there and that has no read on its way, and return those
    /// profiles.
    pub(crate) fn start_wanted_session_reads(&mut self) -> Vec<Profile> {
        let wanted = std::mem::take(&mut self.sessions_wanted);

        self.shown
            .iter_mut()
            .filter(|shown| {
                let is_wanted = wanted
                    .iter()
                    .any(|profile| is_same_profile(profile, shown.profile()));
                is_wanted && shown.has_config_dir()
            })
            .filter_map(|shown| {
                shown.start_session_read().then(|| shown.profile().clone())
            })
            .collect()
    }

    /// Take the sessions of one shown profile.
    pub(crate) fn apply_sessions(&mut self, loaded: LoadedSessions) {
        let Some(shown) = shown_mut(&mut self.shown, &loaded.profile) else {
            return;
        };

        shown.apply_sessions(loaded.sessions, loaded.missing_folders);
        self.rebuild_projects();
    }

    /// Start a count of the tokens of each shown profile whose config
    /// folder exists, that `which` picks and that has none on its way, and
    /// return those profiles. While the first read of the list prices is
    /// on its way, as `waits_for_prices` tells, the counts wait for it and
    /// start once it answers, so a start reads the session files once
    /// (issue 11 of spec 2026-11-23-accounts-apart-from-profiles).
    pub(crate) fn start_spend_reads(
        &mut self,
        which: Which,
        waits_for_prices: bool,
    ) -> Vec<Profile> {
        let mut started = Vec::new();

        for shown in &mut self.shown {
            let spend = shown.spend();
            let is_wanted = shown.has_config_dir()
                && !spend.reads().is_reading()
                && spend.reads().is_wanted(which);
            if !is_wanted {
                continue;
            }

            if waits_for_prices {
                shown.spend_waits_for_prices();
            } else if shown.start_spend_count() {
                started.push(shown.profile().clone());
            }
        }

        started
    }

    /// Take the tokens of one shown profile.
    pub(crate) fn apply_spend(&mut self, loaded: LoadedSpend) {
        let Some(shown) = shown_mut(&mut self.shown, &loaded.profile) else {
            return;
        };

        shown.apply_spend(loaded.spend, loaded.counted_at);
    }

    /// The list prices changed: every shown profile wants a new count of
    /// its tokens, whose money follows the new prices.
    pub(crate) fn wait_for_prices(&mut self) {
        for shown in &mut self.shown {
            shown.spend_waits_for_prices();
        }
    }

    /// Start a count of the tokens of each shown profile that waits for
    /// the list prices, unless a count is on its way: that one starts once
    /// it ends. Returns those profiles.
    pub(crate) fn start_counts_at_new_prices(&mut self) -> Vec<Profile> {
        self.shown
            .iter_mut()
            .filter(|shown| {
                shown.has_config_dir() && shown.spend().waits_for_prices()
            })
            .filter_map(|shown| {
                shown.start_spend_count().then(|| shown.profile().clone())
            })
            .collect()
    }

    /// Make the projects again from the sessions of every profile.
    fn rebuild_projects(&mut self) {
        let read = self.shown.iter().filter_map(|shown| {
            let sessions = shown.sessions()?;
            Some((shown.profile(), sessions))
        });

        self.projects = otty_agents::projects(read);
    }
}

/// The profile `profile` among `shown`, to take what was read of it.
fn shown_mut<'a>(
    shown: &'a mut [ProfileState],
    profile: &Profile,
) -> Option<&'a mut ProfileState> {
    shown
        .iter_mut()
        .find(|shown| is_same_profile(shown.profile(), profile))
}

/// Whether `a` and `b` are the same profile: the same agent with the same
/// config folder, which no two profiles of an agent share. Its name may
/// differ after an edit.
fn is_same_profile(a: &Profile, b: &Profile) -> bool {
    a.agent() == b.agent() && a.config_dir() == b.config_dir()
}
