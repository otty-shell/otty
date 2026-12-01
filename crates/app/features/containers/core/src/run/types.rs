use otty_containers::{PortProtocol, RestartPolicy};

/// A drop-down of the Run form, whose list may be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunList {
    /// The engine the container runs on.
    Engine,
    /// The network the container joins.
    Network,
}

/// One change the user made in the Run form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEdit {
    Image(String),
    Name(String),
    PullMissing(bool),
    CommandInput(String),
    CommandSubmit,
    CommandBackspace,
    CommandRemove(usize),
    PortHost(usize, String),
    PortContainer(usize, String),
    PortProtocol(usize, PortProtocol),
    AddPort,
    RemovePort(usize),
    EnvName(usize, String),
    EnvValue(usize, String),
    AddEnv,
    RemoveEnv(usize),
    VolumeSource(usize, String),
    VolumeTarget(usize, String),
    VolumeReadOnly(usize, bool),
    VolumeRelabel(usize, bool),
    AddVolume,
    RemoveVolume(usize),
    Network(String),
    Restart(RestartPolicy),
    AutoRemove(bool),
}
