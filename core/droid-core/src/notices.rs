//! A notice: something Claude did that the user may want to know of ("done", "question",
//! "still working"). It goes to places: a droid, the Mac's own sound and notch, a paired
//! Mac, phones. This file knows none of them. Each place is something that can be told;
//! a new place is added to the list where the program is put together, and nothing here or
//! in the other places changes.

use crate::session::SessionInfo;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Something happened: "done", "question", "permission", "error", …
    Event(String),
    /// Claude is busy for about `ttl` more seconds; `force`: even right after a turn ended.
    Working { ttl: u32, force: bool },
}

/// Somewhere a notice goes.
pub trait NoticePlace {
    /// Take the notice. `heard_before` says whether a place told earlier made itself heard
    /// with it; a place that only speaks when nobody else did asks it. It may cost a
    /// question to that place, so it is asked only when the answer matters.
    fn tell(&self, notice: &Notice, session: &SessionInfo, heard_before: &dyn Fn() -> bool);

    /// After `tell`: did this place make itself heard with the notice?
    fn heard(&self, _notice: &Notice) -> bool { false }
}

/// Tell every place, in order.
pub fn tell_all(places: &[&dyn NoticePlace], notice: &Notice, session: &SessionInfo) {
    for (at, place) in places.iter().enumerate() {
        let earlier = &places[..at];
        place.tell(notice, session, &|| earlier.iter().any(|p| p.heard(notice)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A place that says what it was told, and whether it then made itself heard.
    struct Loud { log: RefCell<Vec<String>>, loud: bool, asked: Cell<u32> }
    impl NoticePlace for Loud {
        fn tell(&self, notice: &Notice, _: &SessionInfo, _: &dyn Fn() -> bool) { self.log.borrow_mut().push(format!("{notice:?}")) }
        fn heard(&self, _: &Notice) -> bool { self.asked.set(self.asked.get() + 1); self.loud }
    }
    /// A place that speaks only when nobody before it did, and only for events.
    struct Shy { spoke: RefCell<Vec<String>> }
    impl NoticePlace for Shy {
        fn tell(&self, notice: &Notice, _: &SessionInfo, heard_before: &dyn Fn() -> bool) {
            if let Notice::Event(event) = notice { if !heard_before() { self.spoke.borrow_mut().push(event.clone()) } }
        }
    }
    fn loud(is: bool) -> Loud { Loud { log: Default::default(), loud: is, asked: Cell::new(0) } }

    #[test]
    fn every_place_is_told_in_order_and_a_later_one_knows_whether_an_earlier_one_was_heard() {
        let session = SessionInfo::default();
        let done = Notice::Event("done".into());
        // The first place makes itself heard: the shy one stays quiet.
        let (first, shy) = (loud(true), Shy { spoke: Default::default() });
        tell_all(&[&first, &shy], &done, &session);
        assert_eq!(first.log.borrow().as_slice(), ["Event(\"done\")"]);
        assert!(shy.spoke.borrow().is_empty());
        // It does not: the shy one speaks.
        let (first, shy) = (loud(false), Shy { spoke: Default::default() });
        tell_all(&[&first, &shy], &done, &session);
        assert_eq!(shy.spoke.borrow().as_slice(), ["done"]);
        // Nobody before it: it speaks.
        let shy = Shy { spoke: Default::default() };
        tell_all(&[&shy], &done, &session);
        assert_eq!(shy.spoke.borrow().as_slice(), ["done"]);
    }

    #[test]
    fn a_place_is_asked_whether_it_was_heard_only_when_someone_wants_to_know() {
        let session = SessionInfo::default();
        // Nobody after it asks: it is not asked (that may cost a question to a server).
        let (first, second) = (loud(true), loud(true));
        tell_all(&[&first, &second], &Notice::Working { ttl: 45, force: false }, &session);
        assert_eq!((first.asked.get(), second.asked.get()), (0, 0));
        assert_eq!(second.log.borrow().len(), 1);
        // The shy one does not care about "working": still nobody is asked.
        let (first, shy) = (loud(true), Shy { spoke: Default::default() });
        tell_all(&[&first, &shy], &Notice::Working { ttl: 45, force: true }, &session);
        assert_eq!(first.asked.get(), 0);
        // For an event it asks, once.
        tell_all(&[&first, &shy], &Notice::Event("done".into()), &session);
        assert_eq!(first.asked.get(), 1);
    }

    #[test]
    fn a_new_place_is_added_without_touching_the_others() {
        // Three places, the third of a kind the first two never heard of.
        struct Counter(Cell<u32>);
        impl NoticePlace for Counter {
            fn tell(&self, _: &Notice, _: &SessionInfo, _: &dyn Fn() -> bool) { self.0.set(self.0.get() + 1) }
        }
        let (first, shy, counter) = (loud(false), Shy { spoke: Default::default() }, Counter(Cell::new(0)));
        for event in ["done", "question"] { tell_all(&[&first, &shy, &counter], &Notice::Event(event.into()), &SessionInfo::default()); }
        assert_eq!((first.log.borrow().len(), shy.spoke.borrow().len(), counter.0.get()), (2, 2, 2));
    }
}
