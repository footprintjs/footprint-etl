//! When it said no, asking again right away does not help. After some wrong logins many systems
//! lock the account, and then nobody gets in. So we ask less and less often.
use super::Failure;
use crate::reasons::Kind;
use serde::{Deserialize, Serialize};

/// Nobody rests longer than this, in seconds.
const LONGEST: i64 = 3600;

/// This source is not asked before `until`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Rest {
    pub until: i64,
    /// So often it said no, one after the other.
    pub times: u32,
    pub kind: Kind,
}

/// After an answer or a failure at this moment. Nothing: it is asked at the next look.
pub fn rest(before: Option<Rest>, failure: Option<Failure>, at: i64, pace: i64) -> Option<Rest> {
    let failure = failure?;
    let kind = failure.kind();
    let refused = before.filter(|r| r.kind == Kind::SaidRefused);
    match failure {
        Failure::SaidRefused => {
            let times = refused.map_or(1, |r| r.times.saturating_add(1));
            let wait = pace.saturating_mul(1 << (times - 1).min(20)).min(LONGEST.max(pace));
            Some(Rest { until: at + wait, times, kind })
        }
        Failure::SaidBusy { after: Some(after) } => Some(Rest { until: at + after.clamp(0, LONGEST), times: 1, kind }),
        // It may be asked at the next look. But only an answer makes good for a refusal.
        _ => refused.map(|r| Rest { until: at, ..r }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finding: a refused login was tried 360 times in an hour.
    #[test]
    fn a_refused_login_is_tried_a_few_times_in_an_hour() {
        let (mut now, mut asked, mut resting) = (0, 0, None);
        while now < 3600 {
            if resting.is_none_or(|r: Rest| r.until <= now) {
                asked += 1;
                resting = rest(resting, Some(Failure::SaidRefused), now, 10);
            }
            now += 10;
        }
        assert_eq!(asked, 9);
        let hour = resting.unwrap();
        assert_eq!(rest(resting, None, now, 10), None, "it answered, so all is forgotten");
        // No connection in between does not say that the login is good now.
        let between = rest(resting, Some(Failure::SaidNoConnection), hour.until, 10);
        assert_eq!(between, Some(Rest { until: hour.until, ..hour }));
        assert_eq!(rest(between, Some(Failure::SaidRefused), hour.until + 10, 10).unwrap().times, hour.times + 1);
        // With a slow pace it is asked at each look.
        assert_eq!(rest(Some(Rest { until: 0, times: 7, kind: Kind::SaidRefused }), Some(Failure::SaidRefused), 0, 28_800).unwrap().until, 28_800);
    }

    #[test]
    fn it_comes_back_when_the_other_side_said() {
        assert_eq!(rest(None, Some(Failure::SaidBusy { after: Some(90) }), 100, 10).unwrap().until, 190);
        assert_eq!(rest(None, Some(Failure::SaidBusy { after: Some(1_000_000) }), 100, 10).unwrap().until, 3700);
        assert_eq!(rest(None, Some(Failure::SaidBusy { after: None }), 100, 10), None);
        assert_eq!(rest(None, Some(Failure::Limit), 100, 10), None);
    }
}
