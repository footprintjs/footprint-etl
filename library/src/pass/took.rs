//! What came of it when a script wanted to save something.

crate::reasons::list! {
    /// Did the database take it?
    Took {
        Yes = "yes", "the database took it";
        NotAllowed = "not_allowed", "the database refused the login";
        NotUnderstood = "not_understood", "the database did not understand all of it, or did not want it";
        Busy = "busy", "the database had too much to do";
        Broken = "error", "the database answered with an error";
        NoConnection = "no_connection", "there was no connection to the database";
        NoAnswer = "no_answer", "the database gave no answer, so nobody knows whether it took it";
        Unreadable = "unreadable", "the answer of the database could not be read";
        NotSent = "not_sent", "we could not send it on";
        CutOff = "cut_off", "our program ended in the middle of it, so nobody knows whether the database took it";
    }
}
impl Took {
    /// By the number of its answer.
    pub fn from_code(code: u16) -> Self {
        match code {
            200..300 => Self::Yes,
            401 | 403 | 407 => Self::NotAllowed,
            429 | 503 => Self::Busy,
            400..500 => Self::NotUnderstood,
            _ => Self::Broken,
        }
    }
    /// Then neither the script nor the database has done anything wrong.
    pub fn is_our_doing(self) -> bool {
        matches!(self, Self::NotSent | Self::CutOff)
    }
    /// The same among the reasons for a missing number.
    pub fn kind(self) -> Option<crate::reasons::Kind> {
        use crate::reasons::Kind;
        Some(match self {
            Self::Yes => return None,
            Self::NotAllowed => Kind::SaidRefused,
            Self::Busy => Kind::SaidBusy,
            Self::NotUnderstood | Self::Broken | Self::Unreadable => Kind::SaidError,
            Self::NoConnection => Kind::SaidNoConnection,
            Self::NoAnswer => Kind::SaidNoAnswer,
            Self::CutOff => Kind::DoorEnded,
            Self::NotSent => Kind::NotSentOn,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasons::Kind;

    #[test]
    fn each_number_of_the_database_has_one_meaning() {
        let took = [200, 204, 299, 300, 302, 400, 401, 403, 404, 413, 422, 429, 500, 503].map(|code| Took::from_code(code).word());
        assert_eq!(took, ["yes", "yes", "yes", "error", "error", "not_understood", "not_allowed", "not_allowed", "not_understood", "not_understood", "not_understood", "busy", "error", "busy"]);
        assert!(Took::ALL.iter().all(|took| took.kind().is_none() == (*took == Took::Yes)));
        // In the first two nobody knows whether it was taken. The last two are our own doing.
        assert_eq!([Took::NoAnswer, Took::CutOff, Took::NotSent].map(Took::kind), [Some(Kind::SaidNoAnswer), Some(Kind::DoorEnded), Some(Kind::NotSentOn)]);
        assert_eq!(Took::ALL.iter().filter(|took| took.is_our_doing()).count(), 2);
    }
}
