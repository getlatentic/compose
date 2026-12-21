//! The prompt `compose ask` sends: the conversation so far, the attached
//! files, then the new message. The window builds the same text in
//! `app/workspace/prompt.ts`; an agent reads both alike, so a chat continues
//! from either.

/// How many prior messages are replayed, oldest dropped first.
const REPLAY_LIMIT: usize = 12;
/// A file is attached whole only up to this many characters; a larger one is
/// named and the agent reads it when it needs it.
const INLINE_LIMIT: usize = 4000;

/// A file attached to the question: its workspace-relative path and its text.
pub struct AttachedFile {
    pub path: String,
    pub text: String,
}

/// One earlier message of the conversation.
pub struct Turn<'a> {
    pub is_user: bool,
    pub content: &'a str,
}

pub fn prompt_with_context(message: &str, files: &[AttachedFile], prior: &[Turn<'_>]) -> String {
    let blocks: Vec<String> = [transcript(prior), file_block(files)]
        .into_iter()
        .flatten()
        .collect();
    let message = message.trim();
    if blocks.is_empty() {
        return message.to_owned();
    }
    format!("{}\n\n{message}", blocks.join("\n\n"))
}

fn transcript(prior: &[Turn<'_>]) -> Option<String> {
    let spoken: Vec<&Turn<'_>> = prior.iter().filter(|turn| !turn.content.trim().is_empty()).collect();
    let recent = &spoken[spoken.len().saturating_sub(REPLAY_LIMIT)..];
    if recent.is_empty() {
        return None;
    }
    let lines: Vec<String> = recent
        .iter()
        .map(|turn| format!("{}: {}", if turn.is_user { "User" } else { "Assistant" }, turn.content.trim()))
        .collect();
    Some(format!("Conversation so far:\n{}", lines.join("\n\n")))
}

fn file_block(files: &[AttachedFile]) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    let entries: Vec<String> = files
        .iter()
        .map(|file| {
            if file.text.chars().count() <= INLINE_LIMIT {
                format!("### {}\n{}", file.path, file.text)
            } else {
                format!("- {} (large; read it for details)", file.path)
            }
        })
        .collect();
    Some(format!("Context files (attached for reference):\n{}", entries.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(is_user: bool, content: &str) -> Turn<'_> {
        Turn { is_user, content }
    }

    #[test]
    fn a_bare_question_is_sent_as_it_is() {
        assert_eq!(prompt_with_context("  Why?  ", &[], &[]), "Why?");
    }

    #[test]
    fn the_conversation_comes_first_then_the_files_then_the_question() {
        let files = [AttachedFile { path: "a.md".into(), text: "alpha".into() }];
        let prior = [turn(true, "Hi"), turn(false, "Hello")];
        assert_eq!(
            prompt_with_context("And now?", &files, &prior),
            "Conversation so far:\nUser: Hi\n\nAssistant: Hello\n\nContext files (attached for reference):\n### a.md\nalpha\n\nAnd now?"
        );
    }

    #[test]
    fn only_the_latest_twelve_messages_are_replayed_and_blank_ones_are_skipped() {
        let texts: Vec<String> = (0..15).map(|n| format!("m{n}")).collect();
        let mut prior: Vec<Turn<'_>> = texts.iter().map(|text| turn(true, text)).collect();
        prior.insert(3, turn(false, "   "));
        let prompt = prompt_with_context("q", &[], &prior);
        assert!(!prompt.contains("m2\n") && prompt.contains("User: m3") && prompt.contains("User: m14"), "{prompt}");
        assert_eq!(prompt.matches("User: ").count(), 12);
    }

    #[test]
    fn a_large_file_is_named_not_attached() {
        let files = [AttachedFile { path: "big.md".into(), text: "x".repeat(INLINE_LIMIT + 1) }];
        let prompt = prompt_with_context("q", &files, &[]);
        assert!(prompt.contains("- big.md (large; read it for details)") && !prompt.contains("xxxx"), "{prompt}");
    }
}
