//! Answers whose fields say what they mean.

/// Something that goes out to people, to a screen or to an LLM. The meaning of each field stands right beside it, and
/// `legend` repeats it. So no field can be without one, and none can be explained that is not there.
macro_rules! explained {
    ($(#[$note:meta])* $name:ident { $($(#[$how:meta])* $field:ident: $kind:ty = $says:literal;)+ }) => {
        $(#[$note])*
        #[derive(Clone, PartialEq, Debug, serde::Serialize)]
        pub struct $name { $(#[doc = $says] $(#[$how])* pub $field: $kind),+ }
        impl $name {
            /// Each field with its meaning, for people and for an LLM.
            pub const FIELDS: &'static [(&'static str, &'static str)] = &[$((stringify!($field), $says)),+];
        }
    };
}
pub(crate) use explained;
