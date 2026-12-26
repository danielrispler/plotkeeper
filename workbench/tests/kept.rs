//! `kept::Kept`: an answer is used again only while its state stands.
use std::{
    cell::Cell,
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};
use studio_workbench::kept::Kept;

type Answers = Kept<&'static str, u32, u32>;

#[test]
fn an_answer_is_used_again_only_while_its_state_stands() {
    let kept = Answers::new(2);
    let asked = Cell::new(0);
    let state = Cell::new(Some(1));
    let ask = |question: &'static str, answer: Result<u32, &'static str>| {
        let count = asked.get();
        let said = kept.get(
            &question,
            || state.get(),
            || {
                asked.set(asked.get() + 1);
                answer
            },
        );
        (said, asked.get() > count)
    };
    assert_eq!(ask("a", Ok(1)), (Ok(1), true));
    assert_eq!(ask("a", Ok(2)), (Ok(1), false), "the state stands");
    state.set(Some(2));
    assert_eq!(ask("a", Ok(3)), (Ok(3), true), "it moved");
    state.set(None);
    assert_eq!(ask("a", Ok(4)), (Ok(4), true), "nothing to tell by");
    state.set(Some(3));
    assert_eq!(ask("a", Err("no")), (Err("no"), true));
    assert_eq!(ask("a", Ok(5)), (Ok(5), true), "a failure is not kept");
    // The two asked last are kept.
    for question in ["b", "a", "c"] {
        assert!(ask(question, Ok(6)).0.is_ok());
    }
    assert_eq!(ask("a", Ok(8)), (Ok(5), false));
    assert_eq!(ask("b", Ok(9)), (Ok(9), true), "asked longest ago");
}

#[test]
fn an_answer_whose_state_moved_while_it_was_asked_is_not_kept() {
    let kept = Answers::new(1);
    let state = Cell::new(1);
    let first = kept.get(
        &"a",
        || Some(state.get()),
        || {
            state.set(2);
            Ok::<_, ()>(1)
        },
    );
    assert_eq!(first, Ok(1));
    assert_eq!(kept.get(&"a", || Some(2), || Ok::<_, ()>(2)), Ok(2));
}

#[test]
fn those_who_ask_at_once_share_one_answer_and_no_wait_for_a_failure() {
    let slow = |count: &AtomicUsize, ms: u64| {
        count.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(ms));
    };
    // The state, none when it cannot be told; what the ask says; and how many ask.
    for (state, answer, asks) in [
        (Some(1), Ok(1), 1),
        (Some(1), Err("no"), 4),
        (None, Ok(1), 4),
    ] {
        let (kept, start) = (Answers::new(1), Barrier::new(4));
        let (asked, told) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let tell = || {
            if state.is_none() {
                slow(&told, 200);
            }
            state
        };
        let ask = || {
            slow(&asked, 50);
            answer
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    start.wait();
                    assert_eq!(kept.get(&"a", tell, ask), answer);
                });
            }
        });
        assert_eq!(asked.into_inner(), asks, "{state:?} {answer:?}");
        // Those who waited for one that could not tell do not each try to as well.
        assert!(told.into_inner() < 4, "{state:?} {answer:?}");
    }
}
