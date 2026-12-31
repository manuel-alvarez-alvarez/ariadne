//! The prompts that wait behind a running turn, in an order that can change
//! (acp-runtime, "Change of a queued message"). A channel holds its items where
//! nobody can reach them, and the user removes and moves their own.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::mpsc;

/// An item of the queue. One with an id is listed, and the user can change it.
pub(crate) trait Queued {
    fn id(&self) -> Option<&str>;
}

type Items<T> = Arc<Mutex<VecDeque<T>>>;

pub(crate) fn queue<T: Queued>() -> (QueueSender<T>, QueueReceiver<T>) {
    let items = Items::default();
    let (wake, woken) = mpsc::unbounded_channel();
    (
        QueueSender {
            items: items.clone(),
            wake,
        },
        QueueReceiver { items, woken },
    )
}

pub(crate) struct QueueSender<T> {
    items: Items<T>,
    /// One token for each item sent. Its receiver closes with the queue's.
    wake: mpsc::UnboundedSender<()>,
}

impl<T> Clone for QueueSender<T> {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            wake: self.wake.clone(),
        }
    }
}

fn lock<T>(items: &Items<T>) -> MutexGuard<'_, VecDeque<T>> {
    items.lock().expect("ACP prompt queue lock")
}

impl<T: Queued> QueueSender<T> {
    /// Add `item` at the end. Gives it back where nobody receives it.
    pub(crate) fn send(&self, item: T) -> Result<(), T> {
        let mut items = lock(&self.items);
        if self.wake.send(()).is_err() {
            return Err(item);
        }
        items.push_back(item);
        Ok(())
    }

    /// Put `item` ahead of every other.
    pub(crate) fn send_first(&self, item: T) -> Result<(), T> {
        let mut items = lock(&self.items);
        if self.wake.send(()).is_err() {
            return Err(item);
        }
        items.push_front(item);
        Ok(())
    }

    /// Take the listed item `id` out. None where it has left already.
    pub(crate) fn remove(&self, id: &str) -> Option<T> {
        let mut items = lock(&self.items);
        let at = items.iter().position(|item| item.id() == Some(id))?;
        items.remove(at)
    }

    /// Move the listed item `id` to `position` among the listed ones, the
    /// last one where `position` is past the end. An item with no id keeps
    /// its place. Gives the listed ids in their new order, or None where
    /// `id` has left.
    pub(crate) fn move_to(&self, id: &str, position: usize) -> Option<Vec<String>> {
        let mut items = lock(&self.items);
        let slots: Vec<usize> = (0..items.len())
            .filter(|at| items[*at].id().is_some())
            .collect();
        let from = slots.iter().position(|at| items[*at].id() == Some(id))?;
        let to = position.min(slots.len() - 1);
        // One swap at a time between neighbouring listed slots.
        if from < to {
            for at in from..to {
                items.swap(slots[at], slots[at + 1]);
            }
        } else {
            for at in (to..from).rev() {
                items.swap(slots[at], slots[at + 1]);
            }
        }
        let ids = slots.iter().filter_map(|at| items[*at].id());
        Some(ids.map(str::to_string).collect())
    }
}

pub(crate) struct QueueReceiver<T> {
    items: Items<T>,
    woken: mpsc::UnboundedReceiver<()>,
}

impl<T> QueueReceiver<T> {
    /// The first item, once there is one. None once every sender is gone and
    /// nothing waits. Safe to drop while it waits.
    pub(crate) async fn recv(&mut self) -> Option<T> {
        loop {
            if let Some(item) = lock(&self.items).pop_front() {
                return Some(item);
            }
            self.woken.recv().await?;
        }
    }
}

/// What still waits goes with the receiver, as with a channel.
impl<T> Drop for QueueReceiver<T> {
    fn drop(&mut self) {
        let dropped = {
            let mut items = lock(&self.items);
            self.woken.close();
            std::mem::take(&mut *items)
        };
        drop(dropped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Item(Option<&'static str>);

    impl Queued for Item {
        fn id(&self) -> Option<&str> {
            self.0
        }
    }

    async fn order(mut receiver: QueueReceiver<Item>) -> Vec<Option<&'static str>> {
        let mut order = Vec::new();
        while let Some(item) = receiver.recv().await {
            order.push(item.0);
        }
        order
    }

    #[tokio::test]
    async fn a_move_reorders_the_listed_items_and_leaves_the_others_in_place() {
        let (sender, receiver) = queue();
        for id in [Some("a"), None, Some("b"), Some("c")] {
            assert!(sender.send(Item(id)).is_ok());
        }
        assert_eq!(sender.move_to("c", 0).unwrap(), ["c", "a", "b"]);
        assert_eq!(sender.move_to("a", 9).unwrap(), ["c", "b", "a"]);
        drop(sender);
        assert_eq!(
            order(receiver).await,
            [Some("c"), None, Some("b"), Some("a")]
        );
    }

    #[tokio::test]
    async fn a_move_of_an_item_that_was_received_is_refused() {
        let (sender, mut receiver) = queue();
        assert!(sender.send(Item(Some("a"))).is_ok());
        assert!(sender.send(Item(Some("b"))).is_ok());
        assert!(receiver.recv().await.is_some());
        assert!(sender.move_to("a", 1).is_none());
        assert_eq!(sender.move_to("b", 0).unwrap(), ["b"]);
    }

    #[tokio::test]
    async fn a_removed_item_is_never_received_and_a_closed_queue_takes_none() {
        let (sender, receiver) = queue();
        assert!(sender.send(Item(Some("a"))).is_ok());
        assert!(sender.send(Item(Some("b"))).is_ok());
        assert!(sender.remove("a").is_some());
        assert!(sender.remove("a").is_none());
        let other = sender.clone();
        drop(receiver);
        assert!(sender.send(Item(None)).is_err());
        assert!(other.move_to("b", 0).is_none());
    }
}
