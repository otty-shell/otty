//! Work of the OTTY app on a thread of its own (issue 08 of spec
//! 2026-11-27-agents-review-followups): [`on_own_thread`] answers with what
//! the work gave, [`on_own_thread_with_steps`] sends each step the work
//! reaches first, and [`wait_for_thread`] only waits for the thread. Not on
//! the runtime's blocking pool: closing the runtime waits for that pool, so
//! a work stuck on a slow shell or download would keep the app from
//! exiting.

use iced::Task;
use iced::futures::channel::{mpsc, oneshot};
use iced::futures::{SinkExt, StreamExt};

/// The name of the threads the work runs on.
const THREAD_NAME: &str = "otty-background";

/// How many messages of one work wait for the window before the work waits
/// too.
const WAITING_MESSAGES: usize = 16;

/// Where a work sends each step it reaches while it runs.
pub type StepReport<S> = Box<dyn Fn(S) + Send>;

/// What the thread of a work with steps sends: each step it reaches, then
/// its answer.
enum Sent<S, T> {
    Step(S),
    Answer(T),
}

/// Run `work` on a thread of its own and answer with `answer` of what it
/// gave. When the thread can not start, or ends without an answer because
/// `work` panicked, the stop is logged with `task`, which says what the
/// work does ("reading the limits of Coder"), and `stopped` gives what to
/// answer with instead.
///
/// # Examples
///
/// ```
/// let task = otty_app_background::on_own_thread(
///     String::from("counting"),
///     || 2 + 2,
///     || 0,
///     |count| format!("{count} found"),
/// );
/// # let _ = task;
/// ```
pub fn on_own_thread<T: Send + 'static, M: Send + 'static>(
    task: String,
    work: impl FnOnce() -> T + Send + 'static,
    stopped: impl FnOnce() -> T + Send + 'static,
    answer: impl FnOnce(T) -> M + Send + 'static,
) -> Task<M> {
    Task::perform(wait_for_thread(work), move |result| {
        let given = result.unwrap_or_else(|| {
            log::warn!("{task} stopped before it answered");
            stopped()
        });
        answer(given)
    })
}

/// Run `work` on a thread of its own, send `step` of each step it reports
/// while it runs, then `answer` of what it gave. When the thread can not
/// start, or ends without an answer, the stop is logged with `task`, which
/// says what the work does, and `stopped` gives what to answer with
/// instead.
///
/// # Examples
///
/// ```
/// let task = otty_app_background::on_own_thread_with_steps(
///     String::from("downloading"),
///     |report| {
///         report(50);
///         "done"
///     },
///     |percent| format!("{percent}%"),
///     || "stopped",
///     String::from,
/// );
/// # let _ = task;
/// ```
pub fn on_own_thread_with_steps<
    T: Send + 'static,
    S: Send + 'static,
    M: Send + 'static,
>(
    task: String,
    work: impl FnOnce(StepReport<S>) -> T + Send + 'static,
    step: impl Fn(S) -> M + Send + 'static,
    stopped: impl FnOnce() -> T + Send + 'static,
    answer: impl FnOnce(T) -> M + Send + 'static,
) -> Task<M> {
    let messages =
        iced::stream::channel(WAITING_MESSAGES, async move |mut output| {
            let (sender, mut sent) = mpsc::unbounded();
            let steps = sender.clone();
            let report: StepReport<S> = Box::new(move |reached| {
                let _ = steps.unbounded_send(Sent::Step(reached));
            });

            let thread = std::thread::Builder::new()
                .name(String::from(THREAD_NAME))
                .spawn(move || {
                    let _ = sender.unbounded_send(Sent::Answer(work(report)));
                });
            if let Err(error) = thread {
                log::warn!("no thread for {task}: {error}");
            }

            while let Some(next) = sent.next().await {
                match next {
                    Sent::Step(reached) => {
                        let _ = output.send(step(reached)).await;
                    },
                    Sent::Answer(given) => {
                        let _ = output.send(answer(given)).await;
                        return;
                    },
                }
            }

            log::warn!("{task} stopped before it answered");
            let _ = output.send(answer(stopped())).await;
        });

    Task::stream(messages)
}

/// Run `work` on a thread of its own and wait for its answer without
/// holding up the runtime. `None` when the thread can not start or ends
/// without an answer, as when `work` panicked.
pub async fn wait_for_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = oneshot::channel();

    let thread = std::thread::Builder::new()
        .name(String::from(THREAD_NAME))
        .spawn(move || {
            let _ = sender.send(work());
        });
    if let Err(error) = thread {
        log::warn!("no thread for background work: {error}");
        return None;
    }

    receiver.await.ok()
}

#[cfg(test)]
mod tests {
    use iced::futures::executor::block_on;
    use iced_test::runtime::Action;
    use iced_test::runtime::task::into_stream;

    use super::*;

    /// Every message `task` sends, in order.
    fn sent<M: Send + 'static>(task: Task<M>) -> Vec<M> {
        let stream = into_stream(task).expect("a task");
        let actions: Vec<Action<M>> = block_on(stream.collect());

        actions
            .into_iter()
            .filter_map(|action| match action {
                Action::Output(message) => Some(message),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_work_answers_with_what_it_gave() {
        let answers = sent(on_own_thread(
            String::from("looking up a folder"),
            || true,
            || false,
            |is_folder| format!("folder: {is_folder}"),
        ));

        assert_eq!(answers, ["folder: true"]);
    }

    #[test]
    fn work_that_stops_without_an_answer_answers_with_the_stopped_value() {
        let answers = sent(on_own_thread(
            String::from("looking up a folder"),
            || -> bool { panic!("the read breaks") },
            || false,
            |is_folder| format!("folder: {is_folder}"),
        ));

        assert_eq!(answers, ["folder: false"]);
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: the steps
    /// a work reaches come in order, before its answer.
    #[test]
    fn the_steps_come_in_order_before_the_answer() {
        let messages = sent(on_own_thread_with_steps(
            String::from("installing"),
            |report| {
                report("reading");
                report("checking");
                "installed"
            },
            |reached| format!("step: {reached}"),
            || "stopped",
            |given| format!("answer: {given}"),
        ));

        assert_eq!(
            messages,
            ["step: reading", "step: checking", "answer: installed"]
        );
    }

    /// Issue 02 of spec 2026-11-27-agents-review-followups: a work with
    /// steps whose thread ends without an answer, such as by a panic,
    /// answers what `stopped` gives.
    #[test]
    fn a_work_with_steps_that_ends_without_an_answer_answers_what_stopped_gives()
     {
        let messages = sent(on_own_thread_with_steps(
            String::from("installing"),
            |_: StepReport<&str>| -> &str { panic!("the work broke") },
            |reached| format!("step: {reached}"),
            || "stopped",
            |given| format!("answer: {given}"),
        ));

        assert_eq!(messages, ["answer: stopped"]);
    }

    #[test]
    fn waiting_for_a_thread_gives_its_answer_or_none() {
        let answer = block_on(wait_for_thread(|| 4));
        let broken = block_on(wait_for_thread(|| -> i32 { panic!("broke") }));

        assert_eq!(answer, Some(4));
        assert_eq!(broken, None);
    }
}
