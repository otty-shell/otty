use std::path::PathBuf;

use otty_agents::{
    Profile, ProjectStats, SessionId, SessionStats, SourceError,
};

use crate::types::ProjectStatsFailure;
use crate::usage::UsageChoice;

/// The open statistics dialog.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StatsDialog {
    subject: StatsSubject,
    read: StatsRead,
    usage: UsageChoice,
}

impl StatsDialog {
    /// What the dialog is about.
    pub(crate) fn subject(&self) -> &StatsSubject {
        &self.subject
    }

    /// What was read for it so far.
    pub(crate) fn read(&self) -> &StatsRead {
        &self.read
    }

    /// What its usage block shows: its own choices, not those of the
    /// profile pages.
    pub(crate) fn usage(&self) -> &UsageChoice {
        &self.usage
    }

    /// The choices of its usage block, to change them.
    pub(crate) fn usage_mut(&mut self) -> &mut UsageChoice {
        &mut self.usage
    }

    /// The dialog about `subject`, while its statistics are read; its
    /// usage block starts on 7 days of tokens by model.
    pub(crate) fn reading(subject: StatsSubject) -> Self {
        Self {
            subject,
            read: StatsRead::Reading,
            usage: UsageChoice::default(),
        }
    }

    /// Take `read`, what was read for the dialog, in place of what it
    /// showed.
    pub(crate) fn fill(&mut self, read: StatsRead) {
        self.read = read;
    }
}

/// What a statistics dialog is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StatsSubject {
    /// One session of a profile, with the title the table shows.
    Session {
        profile: Profile,
        session: SessionId,
        title: String,
    },
    /// The project in this folder.
    Project(PathBuf),
}

/// What was read for a statistics dialog.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StatsRead {
    /// The read is on its way: the dialog shows the spinner.
    Reading,
    /// The statistics of the session.
    Session(SessionStats),
    /// What each profile's files tell about the project, in the order of
    /// the profiles.
    Project(Vec<(Profile, ProjectStats)>),
    /// Why the statistics of the session could not be read.
    SessionFailed(SourceError),
    /// Why the statistics of the project could not be read, with the
    /// profile whose files failed.
    ProjectFailed(ProjectStatsFailure),
}
