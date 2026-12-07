//! The user's saved prompts: messages they send to Claude Code sessions again and again,
//! each with a name. Kept in `prompts.json` in the data folder, a list of
//! `{"name": "...", "text": "..."}` in the order the user made them.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub name: String,
    pub text: String,
}

/// The saved prompts. No file, or one that cannot be read, is no prompts.
pub fn list(file: &Path) -> Vec<Prompt> {
    std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Written beside the file and moved over it: never a half-written list.
fn write(file: &Path, prompts: &[Prompt]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(prompts).map_err(|e| e.to_string())? + "\n";
    if let Some(folder) = file.parent() { let _ = std::fs::create_dir_all(folder); }
    let beside = file.with_extension("json.new");
    std::fs::write(&beside, text).and_then(|_| std::fs::rename(&beside, file)).map_err(|e| {
        let _ = std::fs::remove_file(&beside);
        format!("The prompts could not be saved: {e}.")
    })
}

fn same(a: &str, b: &str) -> bool { a.to_lowercase() == b.to_lowercase() }

/// Save a prompt. `was` is the name it had: empty for a new one, else the one to change
/// (its name, its text or both); it keeps its place in the list. Names are told apart
/// without regard to capitals. Err says what stood in the way, and nothing is changed.
pub fn save(file: &Path, was: &str, name: &str, text: &str) -> Result<(), String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim();
    if name.is_empty() { return Err("Give the prompt a name.".into()) }
    if text.is_empty() { return Err("The prompt has no text.".into()) }
    let mut prompts = list(file);
    let place = if was.is_empty() { None } else {
        Some(prompts.iter().position(|p| same(&p.name, was)).ok_or_else(|| format!("There is no prompt called “{was}” any more."))?)
    };
    if prompts.iter().enumerate().any(|(index, p)| Some(index) != place && same(&p.name, &name)) {
        return Err(format!("Another prompt is already called “{name}”."));
    }
    let prompt = Prompt { name, text: text.to_string() };
    match place {
        Some(index) => prompts[index] = prompt,
        None => prompts.push(prompt),
    }
    write(file, &prompts)
}

/// Delete the prompt with this name. False when there is none, or the file could not be
/// written (then nothing is deleted).
pub fn remove(file: &Path, name: &str) -> bool {
    let mut prompts = list(file);
    let Some(index) = prompts.iter().position(|p| same(&p.name, name)) else { return false };
    prompts.remove(index);
    write(file, &prompts).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("droid-core-prompts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("prompts.json")
    }

    fn names(file: &Path) -> Vec<String> { list(file).into_iter().map(|p| p.name).collect() }

    #[test]
    fn no_file_and_a_broken_file_are_no_prompts() {
        let file = scratch("none");
        assert!(list(&file).is_empty());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "not json").unwrap();
        assert!(list(&file).is_empty());
    }

    #[test]
    fn a_saved_prompt_is_there_when_read_again() {
        let file = scratch("save");
        save(&file, "", "  Run   the tests ", " Run the full test suite\nand say what failed. \n").unwrap();
        save(&file, "", "Review", "Review the diff — ¿algo raro?").unwrap();
        assert_eq!(list(&file), vec![
            Prompt { name: "Run the tests".into(), text: "Run the full test suite\nand say what failed.".into() },
            Prompt { name: "Review".into(), text: "Review the diff — ¿algo raro?".into() },
        ]);
    }

    #[test]
    fn a_prompt_is_renamed_and_edited_in_its_place() {
        let file = scratch("edit");
        for name in ["one", "two", "three"] { save(&file, "", name, "text").unwrap() }
        save(&file, "TWO", "second", "new text").unwrap();
        assert_eq!(names(&file), ["one", "second", "three"]);
        assert_eq!(list(&file)[1].text, "new text");
        // Only its capitals change: that is the same prompt, not a second one.
        save(&file, "second", "Second", "new text").unwrap();
        assert_eq!(names(&file), ["one", "Second", "three"]);
    }

    #[test]
    fn what_cannot_be_saved_says_why_and_changes_nothing() {
        let file = scratch("refuse");
        save(&file, "", "one", "text").unwrap();
        save(&file, "", "two", "text").unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(save(&file, "", "  ", "text").unwrap_err().contains("name"));
        assert!(save(&file, "", "three", " \n ").unwrap_err().contains("no text"));
        assert!(save(&file, "", "ONE", "text").unwrap_err().contains("already"));
        assert!(save(&file, "two", "one", "text").unwrap_err().contains("already"));
        assert!(save(&file, "gone", "four", "text").unwrap_err().contains("no prompt"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn a_deleted_prompt_is_gone_and_the_others_stay() {
        let file = scratch("remove");
        for name in ["one", "two", "three"] { save(&file, "", name, "text").unwrap() }
        assert!(remove(&file, "Two"));
        assert!(!remove(&file, "two"));
        assert_eq!(names(&file), ["one", "three"]);
        assert!(!file.with_extension("json.new").exists());
    }
}
