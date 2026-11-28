//! What is typed into a box that searches a list: words, each of which is to be found in
//! what is listed, and each of which is a pattern, as `triq list --filter` reads one.
use regex_lite::{Regex, RegexBuilder};

/// What is searched for: each word that was typed, as it was written, in small letters, and
/// as the pattern it is, if it is one.
pub struct Search {
    words: Vec<(String, Option<Regex>)>,
}

impl Search {
    /// What was typed, cut into its words. A word is a regular expression: `alpha|bravo` is
    /// either, `^robot/` what begins so, `pose$` what ends so.
    pub fn new(typed: &str) -> Self {
        let pattern = |word: &str| RegexBuilder::new(word).case_insensitive(true).build().ok();
        Self { words: typed.split_whitespace().map(|word| (word.to_lowercase(), pattern(word))).collect() }
    }

    /// Whether something is among what is searched for: each word is found in its name or in
    /// what is said under it, in capitals or not. With nothing typed, everything is.
    ///
    /// A word is found as the pattern it is, and also as it is written: `position[1]` is the
    /// pattern for `position1`, and finds what is called `position[1]` as well; and a word that
    /// is no pattern, as one is while it is being typed, is looked for as written alone.
    pub fn finds(&self, name: &str, about: &str) -> bool {
        let written = [name.to_lowercase(), about.to_lowercase()];
        self.words.iter().all(|(word, pattern)| {
            let as_pattern = |pattern: &Regex| pattern.is_match(name) || pattern.is_match(about);
            written.iter().any(|said| said.contains(word)) || pattern.as_ref().is_some_and(as_pattern)
        })
    }
}
