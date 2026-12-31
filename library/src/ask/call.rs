//! A call that ends in time, also when the other side never comes back.
use super::{Answer, Failure, Source};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How a call is made. `None`: our own code broke in it.
pub trait Calls: Send + Sync {
    fn call(&self, place: usize, source: &Arc<dyn Source>, limit: Duration) -> Option<Result<Answer, Failure>>;
}

/// Right here. Only for sources that keep the limit themselves, such as invented ones.
pub struct Here;
impl Calls for Here {
    fn call(&self, _: usize, source: &Arc<dyn Source>, limit: Duration) -> Option<Result<Answer, Failure>> {
        catch_unwind(AssertUnwindSafe(|| source.ask(limit))).ok()
    }
}

/// In a thread of its own, so nothing that hangs can stop the loop. Nobody can end such a thread
/// from outside. So as long as it hangs, there is no second call to the same source.
#[derive(Default)]
pub struct InTime(Mutex<Vec<Arc<AtomicBool>>>);
/// A source gets this much longer than it was told, to end the call itself.
pub const GRACE: Duration = Duration::from_millis(500);
impl Calls for InTime {
    fn call(&self, place: usize, source: &Arc<dyn Source>, limit: Duration) -> Option<Result<Answer, Failure>> {
        let busy = {
            let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
            while all.len() <= place {
                all.push(Arc::default());
            }
            all[place].clone()
        };
        if busy.swap(true, Ordering::AcqRel) {
            return Some(Err(Failure::StillHanging));
        }
        let (send, receive) = channel();
        let (theirs, source) = (busy.clone(), source.clone());
        let begun = std::thread::Builder::new().name("ask".into()).spawn(move || {
            let answer = catch_unwind(AssertUnwindSafe(|| source.ask(limit)));
            theirs.store(false, Ordering::Release);
            // Nobody listens any more when it took too long.
            let _ = send.send(answer);
        });
        if let Err(error) = begun {
            busy.store(false, Ordering::Release);
            return Some(Err(Failure::NotStarted { code: error.raw_os_error().unwrap_or(0).into() }));
        }
        match receive.recv_timeout(limit + GRACE) {
            Ok(answer) => answer.ok(),
            Err(RecvTimeoutError::Timeout) => Some(Err(Failure::Limit)),
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::time::Instant;

    /// It answers as soon as nobody holds it.
    #[derive(Default)]
    struct Held(AtomicBool);
    impl Source for Held {
        fn ask(&self, _: Duration) -> Result<Answer, Failure> {
            while self.0.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(Answer::default())
        }
    }
    struct Broken;
    impl Source for Broken {
        fn ask(&self, _: Duration) -> Result<Answer, Failure> {
            panic!("broken")
        }
    }

    #[test]
    fn a_call_that_hangs_is_left_alone_and_not_made_again() {
        let (calls, held) = (InTime::default(), Arc::new(Held(true.into())));
        let (slow, other): (Arc<dyn Source>, Arc<dyn Source>) = (held.clone(), Arc::new(Held::default()));
        let limit = Duration::from_millis(10);
        assert_eq!(calls.call(1, &slow, limit), Some(Err(Failure::Limit)));
        assert_eq!(calls.call(1, &slow, limit), Some(Err(Failure::StillHanging)));
        assert_eq!(calls.call(0, &other, limit), Some(Ok(Answer::default())), "the others go on");
        held.0.store(false, Relaxed);
        let mut again = calls.call(1, &other, limit);
        while again == Some(Err(Failure::StillHanging)) {
            again = calls.call(1, &other, limit);
        }
        assert_eq!(again, Some(Ok(Answer::default())), "it came back, so it is asked again");
    }

    /// On a busy computer one of them may take longer, but never all five.
    #[test]
    fn nobody_waits_much_longer_than_the_limit() {
        let held = Arc::new(Held(true.into()));
        let source: Arc<dyn Source> = held.clone();
        let is_in_time = |_| {
            let begun = Instant::now();
            assert_eq!(InTime::default().call(0, &source, Duration::from_millis(10)), Some(Err(Failure::Limit)));
            begun.elapsed() < GRACE * 2
        };
        assert!((0..5).any(is_in_time));
        held.0.store(false, Relaxed);
    }

    #[test]
    fn a_source_of_ours_that_breaks_does_not_break_the_loop() {
        let broken: Arc<dyn Source> = Arc::new(Broken);
        let calls = InTime::default();
        for _ in 0..2 {
            assert_eq!((calls.call(0, &broken, GRACE), Here.call(0, &broken, GRACE)), (None, None));
        }
    }
}
