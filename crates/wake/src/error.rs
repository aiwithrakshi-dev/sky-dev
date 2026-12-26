/// Why Sky-Dev cannot listen for a name. Each one says what to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WakeError {
    #[error("Type a name first, such as “Hey Jarvis”.")]
    Empty,
    #[error(
        "There are no letters in this name. Type one that people can say, such as “Hey Jarvis”."
    )]
    NoLetters,
    #[error(
        "Sky-Dev can only read names in English, Hindi or Kannada letters. Type it in one of these."
    )]
    Script,
    #[error(
        "This name is so short that Sky-Dev would hear it all the time. Put “Hey” before it, or choose a longer one."
    )]
    TooShort,
    #[error("This name is too long. Use five words at most.")]
    TooLong,
    #[error(
        "People say this all day, so Sky-Dev would open when nobody wants it. Add a name, such as “Hey Jarvis”."
    )]
    Everyday,
    #[error(
        "Sky-Dev cannot listen for its name on this kind of computer. Click it or use the talk shortcut instead."
    )]
    WrongSystem,
    #[error(
        "The files that Sky-Dev needs to hear its name are missing or damaged. Install Sky-Dev again."
    )]
    Files,
    #[error("Sky-Dev could not start to listen for its name. Restart Sky-Dev, then try again.")]
    Broken,
}
