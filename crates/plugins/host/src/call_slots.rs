//! What the running call of a batch started and holds, one kind in each
//! [`CallSlots`]: the programs it talks to, or its hidden terminals. Each
//! is kept to its time, a call holds at most [`RUNNING_CAP`] of a kind at
//! once, and what a call started is stopped when it ends, so a handle kept
//! past its call finds nothing (spec "Host operations").

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::operations::OperationError;

/// The most programs one call may talk to at once, and the most hidden
/// terminals it may keep at once, so a plugin can not start programs
/// without end.
pub(crate) const RUNNING_CAP: usize = 4;

/// The number of a started item. Numbers never repeat in a batch, so a
/// handle of a stopped item never reaches an item started after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotHandle(u64);

/// The items of one kind the running call of a batch started, such as
/// its talks.
pub(crate) struct CallSlots<T> {
    what: &'static str,
    lasts: Duration,
    stop: fn(&mut T),
    next: u64,
    slots: BTreeMap<u64, Started<T>>,
    was_refused: bool,
}

impl<T> CallSlots<T> {
    /// Whether the host refused the running call a start of this kind
    /// because OTTY starts none now, such as in a read while Agents mode
    /// is away.
    pub(crate) fn was_refused(&self) -> bool {
        self.was_refused
    }

    /// No item yet. `what` names the kind in errors, such as `talk`; each
    /// item lasts at most `lasts` from its start, and `stop` stops one.
    pub(crate) fn new(
        what: &'static str,
        lasts: Duration,
        stop: fn(&mut T),
    ) -> Self {
        Self {
            what,
            lasts,
            stop,
            next: 0,
            slots: BTreeMap::new(),
            was_refused: false,
        }
    }

    /// A call begins: nothing was refused in it yet.
    pub(crate) fn start_call(&mut self) {
        self.was_refused = false;
    }

    /// The call ended: every item it started is stopped, and the handles
    /// it gave find nothing any more.
    pub(crate) fn end_call(&mut self) {
        self.stop_all();
    }

    /// Refuses one more item once the call holds [`RUNNING_CAP`].
    pub(crate) fn check_room(&self) -> Result<(), OperationError> {
        if self.slots.len() < RUNNING_CAP {
            return Ok(());
        }

        Err(OperationError::Failed(format!(
            "a call may keep at most {RUNNING_CAP} {}s at once",
            self.what
        )))
    }

    /// The host refused the running call a start of this kind: OTTY
    /// starts none now.
    pub(crate) fn note_refused(&mut self) {
        self.was_refused = true;
    }

    /// Keeps `item`, which the plugin names `name`, until its time is up
    /// or its call ends.
    pub(crate) fn insert(&mut self, name: &str, item: T) -> SlotHandle {
        let started = Started {
            name: name.to_string(),
            deadline: Instant::now() + self.lasts,
            item,
        };

        let number = self.next;
        self.next += 1;
        self.slots.insert(number, started);

        SlotHandle(number)
    }

    /// The item of `handle`, if its call still runs.
    pub(crate) fn running(
        &mut self,
        handle: SlotHandle,
    ) -> Result<&mut Started<T>, OperationError> {
        self.slots.get_mut(&handle.0).ok_or_else(|| {
            OperationError::Failed(format!(
                "the {} ended with the call that started it",
                self.what
            ))
        })
    }

    /// Stops the item of `handle` once its time has passed at `now`.
    pub(crate) fn expire_past(
        &mut self,
        handle: SlotHandle,
        now: Instant,
    ) -> Result<(), OperationError> {
        let started = self.running(handle)?;
        if now < started.deadline {
            return Ok(());
        }

        let name = started.name.clone();
        self.stop_one(handle);

        Err(OperationError::TimedOut(format!(
            "the {} of {name} ran past {} s and was stopped",
            self.what,
            self.lasts.as_secs()
        )))
    }

    /// The plugin dropped `handle`: its item is stopped.
    pub(crate) fn stop_one(&mut self, handle: SlotHandle) {
        if let Some(mut started) = self.slots.remove(&handle.0) {
            (self.stop)(&mut started.item);
        }
    }

    fn stop_all(&mut self) {
        for mut started in std::mem::take(&mut self.slots).into_values() {
            (self.stop)(&mut started.item);
        }
    }
}

impl<T> Drop for CallSlots<T> {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// One item the running call started: the name the plugin gave it, when
/// its time is up, and the item.
pub(crate) struct Started<T> {
    name: String,
    deadline: Instant,
    item: T,
}

impl<T> Started<T> {
    /// The name the plugin started it by, such as a program's.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// When its time is up.
    pub(crate) fn deadline(&self) -> Instant {
        self.deadline
    }

    /// The item.
    pub(crate) fn item(&self) -> &T {
        &self.item
    }

    /// The item, to change.
    pub(crate) fn item_mut(&mut self) -> &mut T {
        &mut self.item
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// A started item that tells whether it was stopped.
    type Flag = Rc<Cell<bool>>;

    fn flags() -> CallSlots<Flag> {
        CallSlots::new("flag", Duration::from_secs(60), |stopped| {
            stopped.set(true);
        })
    }

    #[test]
    fn a_call_keeps_at_most_four_at_once() {
        let mut slots = flags();

        let kept: Vec<SlotHandle> = (0..RUNNING_CAP)
            .map(|_| slots.insert("flag", Flag::default()))
            .collect();
        let full = slots.check_room();
        slots.stop_one(kept[0]);
        let room = slots.check_room();

        assert_eq!(
            full,
            Err(OperationError::Failed(
                "a call may keep at most 4 flags at once".to_string()
            ))
        );
        assert_eq!(room, Ok(()));
    }

    #[test]
    fn a_handle_of_an_ended_call_finds_nothing_and_its_item_is_stopped() {
        let mut slots = flags();
        let stopped = Flag::default();
        slots.start_call();
        slots.note_refused();
        let handle = slots.insert("flag", Rc::clone(&stopped));

        slots.end_call();
        slots.start_call();

        assert!(stopped.get());
        assert!(!slots.was_refused(), "a new call");
        assert_eq!(
            slots.running(handle).err(),
            Some(OperationError::Failed(
                "the flag ended with the call that started it".to_string()
            ))
        );
    }

    #[test]
    fn an_item_past_its_time_is_stopped() {
        let mut slots = flags();
        let stopped = Flag::default();
        let handle = slots.insert("seven", Rc::clone(&stopped));
        let started = Instant::now();

        let in_time = slots.expire_past(handle, started);
        let late = slots.expire_past(handle, started + Duration::from_secs(61));

        assert_eq!(in_time, Ok(()));
        assert_eq!(
            late,
            Err(OperationError::TimedOut(
                "the flag of seven ran past 60 s and was stopped".to_string()
            ))
        );
        assert!(stopped.get());
        assert!(slots.running(handle).is_err());
    }

    #[test]
    fn a_handle_of_a_stopped_item_does_not_reach_the_next_one() {
        let mut slots = flags();
        let first = slots.insert("a", Flag::default());
        slots.stop_one(first);
        let next_stopped = Flag::default();
        let next = slots.insert("b", Rc::clone(&next_stopped));

        let old = slots
            .running(first)
            .map(|started| started.name().to_string());
        slots.stop_one(first);
        let name = slots
            .running(next)
            .map(|started| started.name().to_string());

        assert_eq!(
            old,
            Err(OperationError::Failed(
                "the flag ended with the call that started it".to_string()
            ))
        );
        assert!(!next_stopped.get());
        assert_eq!(name, Ok("b".to_string()));
    }

    #[test]
    fn what_is_left_is_stopped_when_the_slots_are_dropped() {
        let mut slots = flags();
        let stopped = Flag::default();
        slots.insert("flag", Rc::clone(&stopped));

        drop(slots);

        assert!(stopped.get());
    }
}
