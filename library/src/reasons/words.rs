//! All words in one place. Each list is complete, so nothing else can get into the facts.

/// A list of words. Each has a few plain words that say what it means.
macro_rules! list {
    ($(#[$note:meta])* $name:ident { $($(#[$about:meta])* $item:ident = $word:literal, $says:literal;)+ }) => {
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        pub enum $name { $($(#[$about])* $item),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$item),+];
            pub const fn word(self) -> &'static str {
                match self { $(Self::$item => $word),+ }
            }
            /// The same in a few plain words, for people and for an LLM.
            pub const fn says(self) -> &'static str {
                match self { $(Self::$item => $says),+ }
            }
            pub fn from_word(word: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|x| x.word() == word)
            }
        }
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, out: S) -> std::result::Result<S::Ok, S::Error> {
                out.serialize_str(self.word())
            }
        }
        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> std::result::Result<Self, D::Error> {
                let word = std::borrow::Cow::<str>::deserialize(from)?;
                Self::from_word(&word).ok_or_else(|| serde::de::Error::custom("a word that is not on the list"))
            }
        }
    };
}
pub(crate) use list;

list! {
    /// Where it was noticed. That is not the same as who is guilty: a refused login can also be
    /// an old password of ours.
    Place {
        TheCall = "the_call", "while asking";
        TheAnswer = "the_answer", "in the answer";
        OurProgram = "our_program", "in our own program";
    }
}

list! {
    /// The reasons. Each stands under a word of the list that all our libraries share.
    Why {
        NoAnswer = "no_answer", "it did not answer in time";
        NoConnection = "no_connection", "there was no connection to it";
        Refused = "refused", "it refused us";
        Busy = "busy", "it was too busy to answer";
        ErrorAnswer = "error_answer", "it answered with an error";
        Empty = "empty", "the answer had nothing for us in it";
        NotInAnswer = "not_in_answer", "it was not in the answer";
        Unreadable = "unreadable", "something came, but it could not be read";
        TwoAnswers = "two_answers", "there were two different numbers for it";
        TooOld = "too_old", "the number was too old";
        Ahead = "ahead", "the number carried a time that has not come yet";
        OurError = "our_error", "something of our own did not work";
        OurTransform = "our_transform", "our own transform gave nothing for it";
        CutOff = "cut_off", "our program ended in the middle of this look";
        NoSignOfLife = "no_sign_of_life", "our program gave no sign of life";
        NotSaved = "not_saved", "the database did not take it";
        NothingYet = "nothing_yet", "it has not come so far";
        NobodyAsked = "nobody_asked", "nobody asked at that time";
        Unknown = "unknown", "we do not know why";
    }
}
impl Why {
    /// The word for it in the list that all our libraries share.
    pub const fn shared(self) -> &'static str {
        match self {
            Self::NoAnswer => "timeout",
            Self::NoConnection | Self::Busy | Self::ErrorAnswer => "unavailable",
            Self::Refused => "not-permitted",
            Self::Empty | Self::NotInAnswer => "no-match",
            Self::Unreadable | Self::Ahead => "invalid-data",
            Self::TwoAnswers => "ambiguous",
            Self::TooOld => "stale",
            Self::NothingYet | Self::OurError | Self::OurTransform | Self::CutOff | Self::NoSignOfLife | Self::NotSaved | Self::NobodyAsked | Self::Unknown => "not-collected",
        }
    }
}

list! {
    /// What exactly was noticed. Whoever notices it picks one of these words. Nobody guesses it
    /// afterwards from the text of an error.
    Kind {
        Limit = "limit", "our time limit ended the call";
        StillHanging = "still_hanging", "an earlier call was still hanging, so no new one was started";
        SaidNoAnswer = "said_no_answer", "the source said that it got no answer in time";
        SaidNoConnection = "said_no_connection", "the source said that there was no connection";
        SaidRefused = "said_refused", "the source said that it was refused";
        SaidBusy = "said_busy", "the source said that the other side was too busy";
        SaidError = "said_error", "the source said that the other side answered with an error";
        ScriptFailed = "script_failed", "the source failed and did not say why";
        NothingYet = "nothing_yet", "no new whole round of it has come so far";
        NeverCame = "never_came", "it has never come, and the door was open for long enough";
        NoAnswerYet = "no_answer_yet", "the database has not answered so far";

        TooLong = "too_long", "the answer was longer than allowed";
        NoText = "no_text", "the answer was no text";
        Packed = "packed", "it was packed, and we do not unpack it";
        NoLines = "no_lines", "there was no line of ours in it";
        NotThere = "not_there", "no line was about it";
        NoValue = "no_value", "a line was about it, but without this number";
        NeverHad = "never_had", "a line was about it, and it has never had this number so far";
        NoNumber = "no_number", "what stood there was no number";
        NoTime = "no_time", "it carried no time that can be read";
        Different = "different", "two of its lines did not agree";
        Old = "old", "its time was longer ago than allowed";
        AheadOfUs = "ahead_of_us", "its time was further ahead of our clock than allowed";

        Step = "step", "a step of ours broke";
        NotStarted = "not_started", "the script could not be started";
        CutOff = "cut_off", "the look had begun and never ended";
        Silent = "silent", "the program ended without a goodbye, or the computer was off";
        Stopped = "stopped", "somebody stopped the program";
        Late = "late", "the look before took too long, or the computer slept";
        DoorClosed = "door_closed", "our door was closed for a part of the time, so nothing could come then";
        DoorEnded = "door_ended", "our door broke in the middle of it, so nobody knows whether the database took it";
        NotSentOn = "not_sent_on", "we could not send it on";
        NotNoted = "not_noted", "we could not write down what came";
        NotKept = "not_kept", "more came at once than we keep of it";
        OffTheList = "off_the_list", "it was not on the list";
        Disk = "disk", "the place of the database was in trouble";
        Lost = "lost", "it was saved once, but the database has lost it";
        Several = "several", "too many different troubles to keep each of them";

        TransformLeftOut = "transform_left_out", "it was in the answer, and our transform gave back no line of it that counts";
        TransformNewName = "transform_new_name", "our transform made up this name, and the settings do not say that it may";
        TransformGaveNone = "transform_gave_none", "our transform gave no number for it that counts";
        TransformNotStarted = "transform_not_started", "our transform could not be started";
        TransformFailed = "transform_failed", "our transform broke";
        TransformLimit = "transform_limit", "our time limit ended our transform";
        TransformUnreadable = "transform_unreadable", "what our transform gave back could not be read";
    }
}
list! {
    /// What else was seen. Each is a number, and it has one of these names.
    Fact {
        Tries = "tries", "how often it was tried at this look";
        Failed = "failed", "how many of these tries failed";
        WaitedMs = "waited_ms", "how long that took altogether, in thousandths of a second";
        Asked = "asked", "0 when it was not asked at this look";
        RestsS = "rests_s", "for how many seconds it is left alone before the next try";
        ComeBackAfterS = "come_back_after_s", "after how many seconds it wants to be asked again";
        MostBytes = "most_bytes", "how long an answer may be";
        Came = "came", "how many different things were in the answer";
        Expected = "expected", "how many different things should have been in it";
        NotOnTheList = "not_on_the_list", "how many things were in it that nobody asked for";
        Lines = "lines", "how many lines carried a value for it";
        AgeS = "age_s", "how many seconds ago its time was";
        AheadS = "ahead_s", "how many seconds its time was ahead";
        LimitS = "limit_s", "how many seconds would have been allowed";
        TookMs = "took_ms", "how long the look before took, in thousandths of a second";
        SleptS = "slept_s", "for how many seconds the computer slept";
        ComputerRestarted = "computer_restarted", "1 when the computer was started again meanwhile";
        Together = "together", "how many have the same trouble since the same look";
        RecorderMissed = "recorder_missed", "1 when the recorder heard nothing of the call";
        WhyBroke = "why_broke", "1 when the search for the reason broke";
        DatabaseSaid = "database_said", "the number of the error that the database gave";
        LeftOut = "left_out", "how many got no row of their own at this look";
        NotUsed = "not_used", "how many lines of this answer were not used";
        ActiveS = "active_s_in_this_hour", "for how many seconds of this hour it was active";
        Transform = "transform", "which transform of this source it was, counted from 1";
        AtLine = "at_line", "which line that the transform gave back could not be read, counted from 1";
        WithARowS = "with_a_row_s_in_this_hour", "for how many seconds of this hour it was active and had a row of its own";
    }
}

list! {
    /// The steps of a look. In the flowchart they have the same names, so a broken one can be named.
    Step {
        Begin = "begin", "where the look begins";
        TimeToAsk = "time-to-ask", "is it time to ask this source?";
        Ask = "ask", "ask one source";
        LeaveAlone = "leave-alone", "do not ask this source yet";
        Transform = "transform", "change what came";
        Sort = "sort", "sort one answer";
        KeepRows = "keep-rows", "save the rows of those who come and go";
        Compare = "compare", "compare with what was said last";
        Why = "why", "find the reason";
        Save = "save", "save the look";
        HowDidItEnd = "how-did-it-end", "see how the look ended";
        WhoIsMissing = "who-is-missing", "see who has no number";
        Words = "words", "write the messages";
        Note = "note", "write the little notebook";
        Send = "send", "send the messages";
        Somewhere = "somewhere", "a step without a name on this list";
    }
}

impl Kind {
    /// There is no number, and still nobody has to do anything about it.
    pub const fn is_calm(self) -> bool {
        matches!(self, Self::NothingYet | Self::NeverHad | Self::Packed)
    }
    pub const fn place(self) -> Place {
        match self {
            Self::Limit | Self::StillHanging | Self::SaidNoAnswer | Self::SaidNoConnection | Self::SaidRefused | Self::SaidBusy | Self::SaidError
            | Self::ScriptFailed | Self::NothingYet | Self::NeverCame | Self::NoAnswerYet => Place::TheCall,
            Self::TooLong | Self::NoText | Self::Packed | Self::NoLines | Self::NotThere | Self::NoValue | Self::NeverHad | Self::NoNumber | Self::NoTime | Self::Different | Self::Old
            | Self::AheadOfUs => Place::TheAnswer,
            Self::Step | Self::NotStarted | Self::CutOff | Self::Silent | Self::Stopped | Self::Late | Self::DoorClosed
            | Self::DoorEnded | Self::NotSentOn | Self::NotNoted | Self::NotKept | Self::OffTheList | Self::Disk | Self::Lost
            | Self::Several | Self::TransformLeftOut | Self::TransformNewName | Self::TransformGaveNone | Self::TransformNotStarted | Self::TransformFailed
            | Self::TransformLimit | Self::TransformUnreadable => Place::OurProgram,
        }
    }
}
