//! Answers kept in memory while what they were read from stands (spec #1683, "Fewer questions"): a caller gives the state an answer hangs
//! on, read afresh at each use, so a kept answer is never older than the question. Nothing here watches a clock or is stored.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

/// The answers to the questions asked last, at most `most` of them.
pub struct Kept<K, S, V> {
    most: usize,
    slots: Mutex<Vec<(K, Shared<S, V>)>>,
}

/// One question's answer, locked while it is asked.
type Shared<S, V> = Arc<Mutex<Slot<S, V>>>;

enum Slot<S, V> {
    Empty,
    /// The answer, and the state it was read in.
    Answered(S, V),
    /// The last ask failed, or there was no state to tell by, at this time.
    Failed(Instant),
}

impl<K: PartialEq + Clone, S: PartialEq, V: Clone> Kept<K, S, V> {
    /// Keeps the answers to `most` questions.
    pub const fn new(most: usize) -> Self {
        Self {
            most,
            slots: Mutex::new(Vec::new()),
        }
    }

    /// The answer to `question`: the kept one when `state` is as it was then, else `ask`'s, kept when `state` did not move meanwhile. Those
    /// who ask the same at once wait for the first one's answer. A failure is not kept, nor is anything when there is no `state` to tell by.
    pub fn get<E>(
        &self,
        question: &K,
        state: impl Fn() -> Option<S>,
        ask: impl FnOnce() -> Result<V, E>,
    ) -> Result<V, E> {
        let asked = Instant::now();
        let slot = self.slot(question);
        let mut kept = slot.lock().unwrap_or_else(PoisonError::into_inner);
        // Whoever this one waited for failed, maybe at a deadline: it asks beside the others, so their waits do not add up.
        if matches!(&*kept, Slot::Failed(at) if *at >= asked) {
            drop(kept);
            return ask();
        }
        // Telling the state may ask git too, and fail at its deadline.
        let Some(before) = state() else {
            *kept = Slot::Failed(Instant::now());
            drop(kept);
            return ask();
        };
        match &*kept {
            Slot::Answered(then, answer) if *then == before => return Ok(answer.clone()),
            _ => {}
        }
        let answer = ask();
        *kept = match &answer {
            Err(_) => Slot::Failed(Instant::now()),
            Ok(answer) if state().as_ref() == Some(&before) => {
                Slot::Answered(before, answer.clone())
            }
            Ok(_) => Slot::Empty,
        };
        answer
    }

    fn slot(&self, question: &K) -> Shared<S, V> {
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        let found = slots.iter().position(|(kept, _)| kept == question);
        let slot = match found {
            Some(at) => slots.remove(at),
            None => (question.clone(), Arc::new(Mutex::new(Slot::Empty))),
        };
        let shared = slot.1.clone();
        // The last asked is at the end, so the one asked longest ago goes first.
        slots.push(slot);
        if slots.len() > self.most {
            slots.remove(0);
        }
        shared
    }
}
