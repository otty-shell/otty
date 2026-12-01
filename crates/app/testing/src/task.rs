//! Running a [`Task`] of the app to its end in a test.

use iced::Task;
use iced::futures::StreamExt;
use iced_test::runtime::Action;
use iced_test::runtime::task::into_stream;

/// Runs `task` to its end on tokio, the runtime the app runs on, and returns
/// every message it sent, in the order they arrived. Widget operations, such
/// as focus or scroll, are skipped; a task with nothing to run sends nothing.
///
/// A task that does real I/O, such as reading a file or starting a program,
/// really does it.
///
/// # Example
///
/// ```
/// use iced::Task;
/// use otty_app_testing::task::task_outputs;
///
/// let outputs = task_outputs(Task::done(1).chain(Task::done(2)));
///
/// assert_eq!(outputs, vec![1, 2]);
/// ```
pub fn task_outputs<T>(task: Task<T>) -> Vec<T> {
    let Some(stream) = into_stream(task) else {
        return Vec::new();
    };

    let runtime = iced::executor::Default::new().expect("a tokio runtime");
    let actions: Vec<Action<T>> = runtime.block_on(stream.collect());

    actions
        .into_iter()
        .filter_map(|action| match action {
            Action::Output(output) => Some(output),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use iced::Task;

    use super::task_outputs;

    #[test]
    fn given_chained_tasks_when_run_then_outputs_keep_their_order() {
        let outputs = task_outputs(Task::done(1).chain(Task::done(2)));

        assert_eq!(outputs, vec![1, 2]);
    }

    #[test]
    fn given_empty_task_when_run_then_nothing_is_returned() {
        let outputs: Vec<u8> = task_outputs(Task::none());

        assert!(outputs.is_empty());
    }
}
